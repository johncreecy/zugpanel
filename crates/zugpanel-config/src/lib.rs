use std::collections::BTreeMap;
use std::env;
use std::fs;
use std::net::{IpAddr, SocketAddr};
use std::time::Duration;

use serde::Deserialize;
use zugpanel_data::{
    CurrentValueSource, DEFAULT_POLL_INTERVAL, Reading, TALK_HOLD_OVER, TargetAction, ToggleAction,
};
use zugpanel_engine::{GraphOptions, History, Scale, Theme, Tile, Widget, tiles_past_the_grid};
use zugpanel_homeassistant::{
    HomeAssistantLock, HomeAssistantSource, HomeAssistantTarget, HomeAssistantToggle,
};
use zugpanel_intercom::{
    DEFAULT_BUZZ_VOLUME_PERCENT, DEFAULT_LONGEST_TALK, DEFAULT_PORT, IntercomSettings,
    MOST_NAME_BYTES,
};
use zugpanel_ntfy::NtfySource;
use zugpanel_postgres::PostgresSource;
use zugpanel_prometheus::PrometheusSource;

mod watch;

pub use watch::{ConfigWatch, WatchAction};

const CONFIG_PATH_VARIABLE: &str = "ZUGPANEL_CONFIG";
const DEFAULT_CONFIG_PATH: &str = "config/local.yaml";

// how many percent a press of a button changes a dimmer by, when the tile does not say
const DEFAULT_DIMMER_STEP: f64 = 10.0;
const HOME_ASSISTANT_TOKEN_VARIABLE: &str = "HA_TOKEN";
const POSTGRES_PASSWORD_VARIABLE: &str = "POSTGRES_PASSWORD";
const NTFY_TOKEN_VARIABLE: &str = "NTFY_TOKEN";
/// The name a panel gives itself in its metrics when the config has none and the machine has no name
pub const DEFAULT_DEVICE_NAME: &str = "zugpanel";

// the version is shown in the nav bar, so it is short
const MAX_VERSION_LENGTH: usize = 12;

// the most a config may ask of the intercom, a longer talk or wait is more likely a typo than a wish
const MOST_LONGEST_TALK: Duration = Duration::from_secs(10 * 60);
const MOST_HOLD_OVER: Duration = Duration::from_secs(5);

/// Where and how this panel shares its own metrics
pub struct MetricsConfig {
    /// The address to listen on, like 0.0.0.0:8082
    pub listen: String,
    /// Names this panel in its metrics so several panels can be told apart
    /// `None` when the config has no name, `metrics_device_name` then picks one
    pub device: Option<String>,
}

/// The name this panel gives itself in its metrics
/// The name from the config when there is one, else the name of the machine, else "zugpanel"
/// So a new panel shows up under its own name with nothing to configure
pub fn metrics_device_name(configured: Option<&str>, hostname: Option<&str>) -> String {
    configured
        .or(hostname)
        .unwrap_or(DEFAULT_DEVICE_NAME)
        .to_string()
}

/// Which screen a panel draws on
#[derive(Default)]
pub struct DisplayConfig {
    /// The framebuffer device to draw on, like /dev/fb1, `None` to use /dev/fb0
    /// Only used by the linux framebuffer panel
    pub framebuffer: Option<String>,
    /// How long without a touch before the screen goes to sleep, `None` to never sleep by itself
    /// Only used by the linux framebuffer panel
    pub sleep_after: Option<Duration>,
}

/// The layout and datasources
///
/// `tile_labels`, `widgets`, `sources`, `actions`, `target_actions` and `tile_pages` have one entry per tile
/// The tiles of all pages are in one list, in the order of the file, first page first
pub struct Config {
    /// The version the config file gives itself, like "7", shown in the nav bar
    pub version: String,
    /// The fingerprint of the file this was made from
    pub fingerprint: String,
    /// How many tiles go side by side, `None` leaves it to the screen to pick what fits
    pub columns: Option<usize>,
    /// How many rows of tiles are shown, `None` leaves it to the screen to pick what fits
    pub rows: Option<usize>,
    /// The names of the pages, in order, which are the tabs of the nav bar
    pub pages: Option<Vec<String>>,
    /// How long each page is shown before the next one, `None` when the pages only change by touch
    pub rotate_every: Option<Duration>,
    /// How often each tile is asked for its value, from its tile, else its source, else the whole file, else 5 seconds
    pub poll_intervals: Vec<Duration>,
    /// The page each tile is on
    pub tile_pages: Vec<usize>,
    /// `None` when the file has no metrics block
    pub metrics: Option<MetricsConfig>,
    pub display: DisplayConfig,
    /// The colors of the screen, the dark theme with the colors the file changes
    pub theme: Theme,
    pub tile_labels: Vec<String>,
    /// What a text tile says, an empty text for every other tile
    pub tile_texts: Vec<String>,
    pub widgets: Vec<Widget>,
    pub sources: Vec<Box<dyn CurrentValueSource>>,
    /// What tapping the tile does, `None` for a tile that is not a toggle
    pub actions: Vec<Option<Box<dyn ToggleAction>>>,
    /// What the buttons of the tile do, `None` for a tile that is not a thermostat
    pub target_actions: Vec<Option<Box<dyn TargetAction>>>,
    /// The panel an intercom or buzz tile talks to, `None` for a tile that is neither
    pub tile_peers: Vec<Option<SocketAddr>>,
    /// `true` for a buzz tile, which sends a buzz and no sound, one entry per tile like `tile_peers`
    pub tile_buzzes: Vec<bool>,
    /// `true` for a clock tile that shows 12 hours with AM and PM, one entry per tile
    pub tile_twelve_hour_clocks: Vec<bool>,
    /// `None` when the file has no intercom tile and no intercom block
    pub intercom: Option<IntercomSettings>,
    /// How long a talking goes on after the finger came up, in case the finger comes back
    pub talk_hold_over: Duration,
}

/// Where the config file is, from ZUGPANEL_CONFIG, else config/local.yaml
pub fn config_path() -> String {
    env::var(CONFIG_PATH_VARIABLE).unwrap_or_else(|_| DEFAULT_CONFIG_PATH.to_string())
}

/// A short name for the contents of a config file, 16 hex digits
///
/// The same text always gives the same fingerprint, on every machine and version
/// It is how a panel says which config it runs, so a change can be checked after it was sent
pub fn fingerprint(text: &str) -> String {
    // FNV-1a, 64 bit
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;

    for byte in text.bytes() {
        hash ^= u64::from(byte);
        hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
    }

    format!("{hash:016x}")
}

/// What a config file holds, for checking it without running the panel
#[derive(Debug, PartialEq, Eq)]
pub struct CheckSummary {
    pub version: String,
    pub fingerprint: String,
    pub pages: usize,
    pub tiles: usize,
    /// Things that are allowed but are probably not what the file means, one line each
    pub warnings: Vec<String>,
}

/// Checks a config file the way the panel loads it, without running the panel
///
/// The tokens and passwords are not looked at, a made up one stands in so a file that uses
/// a source can be checked on a machine that does not have them
pub fn check_file(path: &str) -> Result<CheckSummary, String> {
    let yaml_text = fs::read_to_string(path)
        .map_err(|error| format!("could not read config file {path}: {error}"))?;

    let stand_in_secrets = Secrets {
        home_assistant_token: Some(String::from("check-only")),
        postgres_password: Some(String::from("check-only")),
        ntfy_token: Some(String::from("check-only")),
    };

    let config = parse_config(&yaml_text, &stand_in_secrets)
        .map_err(|message| format!("config file {path}: {message}"))?;

    let warnings = tiles_past_the_grid_warnings(&config);

    Ok(CheckSummary {
        version: config.version,
        fingerprint: config.fingerprint,
        pages: config.pages.map_or(1, |names| names.len()),
        tiles: config.widgets.len(),
        warnings,
    })
}

// A tile past the last row of the grid is not drawn, and nothing says so on the panel
// One warning for each page that has some, naming its tiles
// With the columns or the rows left out the screen picks them, so the file cannot say what fits
fn tiles_past_the_grid_warnings(config: &Config) -> Vec<String> {
    let (Some(columns), Some(rows)) = (config.columns, config.rows) else {
        return Vec::new();
    };

    let tiles: Vec<Tile> = config
        .widgets
        .iter()
        .zip(&config.tile_pages)
        .map(|(widget, page)| Tile::new(*widget).with_page(*page))
        .collect();

    let page_count = config.pages.as_ref().map_or(1, Vec::len);
    let mut warnings = Vec::new();

    for page in 0..page_count {
        let hidden_tiles = tiles_past_the_grid(&tiles, page, columns, rows);
        if hidden_tiles.is_empty() {
            continue;
        }

        let hidden_labels: Vec<String> = hidden_tiles
            .iter()
            .map(|&tile_number| {
                let label = config
                    .tile_labels
                    .get(tile_number)
                    .map_or("", String::as_str);
                format!("\"{label}\"")
            })
            .collect();

        let page_name = config
            .pages
            .as_ref()
            .and_then(|names| names.get(page))
            .map(|name| format!("page \"{name}\""))
            .unwrap_or_else(|| String::from("the tiles"));

        warnings.push(format!(
            "{page_name} has more than fits the grid of {columns} columns and {rows} rows, \
             these are not shown: {}",
            hidden_labels.join(", ")
        ));
    }

    warnings
}

/// Load from configuration yaml
pub fn load() -> Result<Config, String> {
    let path = config_path();

    let yaml_text = fs::read_to_string(&path)
        .map_err(|error| format!("could not read config file {path}: {error}"))?;

    let secrets = Secrets {
        home_assistant_token: env::var(HOME_ASSISTANT_TOKEN_VARIABLE).ok(),
        postgres_password: env::var(POSTGRES_PASSWORD_VARIABLE).ok(),
        ntfy_token: env::var(NTFY_TOKEN_VARIABLE).ok(),
    };

    parse_config(&yaml_text, &secrets).map_err(|message| format!("config file {path}: {message}"))
}

/// The passwords and tokens that stay out of the yaml, they come from environment variables
#[derive(Default)]
pub struct Secrets {
    /// For home assistant sources, from HA_TOKEN
    pub home_assistant_token: Option<String>,
    /// For postgres sources, from POSTGRES_PASSWORD
    pub postgres_password: Option<String>,
    /// For ntfy sources, from NTFY_TOKEN, a server that lets anyone read needs none
    pub ntfy_token: Option<String>,
}

/// Prase the configuration yaml
pub fn parse_config(yaml_text: &str, secrets: &Secrets) -> Result<Config, String> {
    let home_assistant_token = secrets.home_assistant_token.as_deref();

    let file_config: FileConfig =
        serde_saphyr::from_str(yaml_text).map_err(|error| format!("invalid yaml: {error}"))?;

    if file_config.layout.columns == Some(0) {
        return Err(String::from("layout columns must be at least 1"));
    }
    if file_config.layout.rows == Some(0) {
        return Err(String::from("layout rows must be at least 1"));
    }

    let FlatTiles { page_names, tiles } = flatten_tiles(&file_config)?;

    let rotate_every = build_rotate_every(file_config.layout.rotate_seconds, &page_names)?;
    let poll_intervals = build_poll_intervals(&file_config, &tiles)?;

    let metrics = build_metrics(file_config.metrics.as_ref())?;
    let display = build_display(file_config.display.as_ref())?;
    let theme = build_theme(file_config.theme.as_ref())?;
    let version = build_version(&file_config.version)?;

    let mut tile_pages = Vec::new();
    let mut tile_labels = Vec::new();
    let mut tile_texts = Vec::new();
    let mut widgets = Vec::new();
    let mut sources = Vec::new();
    let mut actions = Vec::new();
    let mut target_actions = Vec::new();
    let mut tile_peers = Vec::new();
    let mut tile_buzzes = Vec::new();
    let mut tile_twelve_hour_clocks = Vec::new();

    for (tile_index, (page_index, tile)) in tiles.iter().enumerate() {
        let tile_number = tile_index + 1;
        tile_pages.push(*page_index);

        let source = build_source(
            tile_number,
            tile,
            &file_config.sources,
            home_assistant_token,
            secrets.postgres_password.as_deref(),
            secrets.ntfy_token.as_deref(),
        )?;
        sources.push(source);
        tile_labels.push(tile.label.clone());
        tile_texts.push(tile.text.clone().unwrap_or_default());

        // a prometheus source loads its history with the query, a postgres tile with a history_query
        let source_can_load_history = match file_config.sources.get(&tile.source) {
            Some(FileSource::Prometheus { .. }) => true,
            Some(FileSource::Postgres { .. }) => tile.history_query.is_some(),
            _ => false,
        };

        let widget = build_widget(
            &describe_tile(tile_number, tile),
            tile,
            source_can_load_history,
        )?;

        // a history_query that nothing would use is probably a mistake
        let loads_history_with_query = matches!(
            &widget,
            Widget::LineGraph(options) if options.history == History::Query
        );
        if tile.history_query.is_some() && !loads_history_with_query {
            let message = format!(
                "{}: history_query is only used with widget: graph and history: query",
                describe_tile(tile_number, tile)
            );
            return Err(message);
        }
        widgets.push(widget);

        let action = build_action(
            tile_number,
            tile,
            &file_config.sources,
            home_assistant_token,
        )?;
        actions.push(action);

        tile_peers.push(build_peer(&describe_tile(tile_number, tile), tile)?);
        tile_buzzes.push(matches!(tile.widget, FileWidget::Buzz));
        tile_twelve_hour_clocks.push(tile.hours == Some(12));

        let target_action = build_target_action(
            tile_number,
            tile,
            &file_config.sources,
            home_assistant_token,
        )?;
        target_actions.push(target_action);
    }

    let intercom = build_intercom(file_config.intercom.as_ref(), &tile_peers, &tile_labels)?;
    let talk_hold_over = build_hold_over(file_config.intercom.as_ref())?;

    Ok(Config {
        version,
        fingerprint: fingerprint(yaml_text),
        columns: file_config.layout.columns,
        rows: file_config.layout.rows,
        pages: page_names,
        rotate_every,
        poll_intervals,
        tile_pages,
        metrics,
        display,
        theme,
        tile_labels,
        tile_texts,
        widgets,
        sources,
        actions,
        target_actions,
        tile_peers,
        tile_buzzes,
        tile_twelve_hour_clocks,
        intercom,
        talk_hold_over,
    })
}

// The tiles of every page in one list
struct FlatTiles<'a> {
    page_names: Option<Vec<String>>,
    // the position of the page of each tile
    tiles: Vec<(usize, &'a FileTile)>,
}

// A plain tiles list gives no pages, and every tile is on page 0
// How often each tile is asked for its value
// A tile's own poll_interval wins, then the one of its source, then the one of the whole file
fn build_poll_intervals(
    file_config: &FileConfig,
    tiles: &[(usize, &FileTile)],
) -> Result<Vec<Duration>, String> {
    let for_the_file = match &file_config.poll_interval {
        Some(text) => parse_range(text).map_err(|error| format!("poll_interval {error}"))?,
        None => DEFAULT_POLL_INTERVAL,
    };

    // every source is checked, also one that no tile uses
    let mut for_each_source = BTreeMap::new();
    for (name, source) in &file_config.sources {
        if let Some(text) = source_poll_interval(source) {
            let interval = parse_range(text)
                .map_err(|error| format!("source {name}: poll_interval {error}"))?;
            for_each_source.insert(name.as_str(), interval);
        }
    }

    let mut intervals = Vec::new();
    for (tile_index, (_, tile)) in tiles.iter().enumerate() {
        let interval = match &tile.poll_interval {
            Some(text) => parse_range(text).map_err(|error| {
                format!(
                    "{}: poll_interval {error}",
                    describe_tile(tile_index + 1, tile)
                )
            })?,
            None => for_each_source
                .get(tile.source.as_str())
                .copied()
                .unwrap_or(for_the_file),
        };
        intervals.push(interval);
    }

    Ok(intervals)
}

fn source_poll_interval(source: &FileSource) -> Option<&str> {
    match source {
        FileSource::HomeAssistant { poll_interval, .. }
        | FileSource::Prometheus { poll_interval, .. }
        | FileSource::Postgres { poll_interval, .. }
        | FileSource::Ntfy { poll_interval, .. } => poll_interval.as_deref(),
    }
}

// The time each page is shown, rotating needs more than one page to rotate through
fn build_rotate_every(
    rotate_seconds: Option<u64>,
    page_names: &Option<Vec<String>>,
) -> Result<Option<Duration>, String> {
    let Some(seconds) = rotate_seconds else {
        return Ok(None);
    };

    if seconds == 0 {
        return Err(String::from("layout rotate_seconds must be at least 1"));
    }

    let page_count = page_names.as_ref().map_or(0, Vec::len);
    if page_count < 2 {
        return Err(String::from(
            "layout rotate_seconds needs at least two pages to rotate through",
        ));
    }

    Ok(Some(Duration::from_secs(seconds)))
}

fn flatten_tiles(file_config: &FileConfig) -> Result<FlatTiles<'_>, String> {
    match (&file_config.tiles, &file_config.pages) {
        (Some(_), Some(_)) => Err(String::from(
            "use either tiles or pages, not both, with pages every tile goes inside a page",
        )),
        (None, None) => Err(String::from("there are no tiles")),
        (Some(tiles), None) => {
            if tiles.is_empty() {
                return Err(String::from("there are no tiles"));
            }

            Ok(FlatTiles {
                page_names: None,
                tiles: tiles.iter().map(|tile| (0, tile)).collect(),
            })
        }
        (None, Some(file_pages)) => {
            if file_pages.is_empty() {
                return Err(String::from("there are no pages"));
            }

            let mut page_names: Vec<String> = Vec::new();
            let mut tiles = Vec::new();

            for (page_index, file_page) in file_pages.iter().enumerate() {
                let page_number = page_index + 1;
                let name = file_page.name.trim();

                if name.is_empty() {
                    let message = format!("page {page_number} needs a name");
                    return Err(message);
                }
                if page_names.iter().any(|existing| existing == name) {
                    let message =
                        format!("page {page_number}: there is already a page named {name}");
                    return Err(message);
                }
                if file_page.tiles.is_empty() {
                    let message = format!("page {page_number} ({name}) has no tiles");
                    return Err(message);
                }

                page_names.push(name.to_string());
                tiles.extend(file_page.tiles.iter().map(|tile| (page_index, tile)));
            }

            Ok(FlatTiles {
                page_names: Some(page_names),
                tiles,
            })
        }
    }
}

fn build_display(file_display: Option<&FileDisplay>) -> Result<DisplayConfig, String> {
    let Some(file_display) = file_display else {
        return Ok(DisplayConfig::default());
    };

    let framebuffer = match &file_display.framebuffer {
        Some(framebuffer) if framebuffer.trim().is_empty() => {
            return Err(String::from(
                "display framebuffer must not be empty, leave it out to use /dev/fb0",
            ));
        }
        Some(framebuffer) => Some(framebuffer.trim().to_string()),
        None => None,
    };

    let sleep_after = match &file_display.sleep_after {
        Some(text) => match parse_range(text) {
            Ok(idle_time) => Some(idle_time),
            Err(error) => return Err(format!("display sleep_after {error}")),
        },
        None => None,
    };

    Ok(DisplayConfig {
        framebuffer,
        sleep_after,
    })
}

// The panel an intercom or buzz tile talks to, None for every other tile
fn build_peer(tile_name: &str, tile: &FileTile) -> Result<Option<SocketAddr>, String> {
    let kind = match tile.widget {
        FileWidget::Intercom => "an intercom",
        FileWidget::Buzz => "a buzz",
        _ => return Ok(None),
    };

    let Some(peer) = &tile.peer else {
        let message = format!("{tile_name}: {kind} tile needs a peer, like 192.168.1.50");
        return Err(message);
    };

    match parse_address(peer) {
        Ok(address) => Ok(Some(address)),
        Err(error) => Err(format!("{tile_name}: peer {error}")),
    }
}

// An address like 192.168.1.50 or 192.168.1.50:5004, the port is the one of the intercom when it is left out
// a name is not taken, so a panel never waits for a name server while its config loads
fn parse_address(text: &str) -> Result<SocketAddr, String> {
    let text = text.trim();

    if let Ok(address) = text.parse::<SocketAddr>() {
        return Ok(address);
    }
    if let Ok(address) = text.parse::<IpAddr>() {
        return Ok(SocketAddr::new(address, DEFAULT_PORT));
    }

    Err(format!(
        "\"{text}\" is not an address, use a number like 192.168.1.50 or 192.168.1.50:{DEFAULT_PORT}"
    ))
}

// What the intercom of the panel listens on and plays, None when nothing in the file uses an intercom
fn build_intercom(
    file_intercom: Option<&FileIntercom>,
    tile_peers: &[Option<SocketAddr>],
    tile_labels: &[String],
) -> Result<Option<IntercomSettings>, String> {
    let peers: Vec<SocketAddr> = tile_peers.iter().flatten().copied().collect();
    if file_intercom.is_none() && peers.is_empty() {
        return Ok(None);
    }

    let mut listen = SocketAddr::from(([0, 0, 0, 0], DEFAULT_PORT));
    let mut device = None;
    let mut name = None;
    let mut buzz_volume_percent = DEFAULT_BUZZ_VOLUME_PERCENT;
    let mut longest_talk = DEFAULT_LONGEST_TALK;
    // sound is played from the panels the tiles talk to, and from any the file adds
    let mut allowed: Vec<IpAddr> = peers.iter().map(SocketAddr::ip).collect();

    if let Some(file_intercom) = file_intercom {
        if let Some(text) = &file_intercom.listen {
            listen = match parse_address(text) {
                Ok(address) => address,
                Err(error) => return Err(format!("intercom listen {error}")),
            };
        }

        for text in file_intercom.allow.iter().flatten() {
            match text.trim().parse::<IpAddr>() {
                Ok(address) => allowed.push(address),
                Err(_) => {
                    return Err(format!(
                        "intercom allow \"{text}\" is not an address, use a number like 192.168.1.50"
                    ));
                }
            }
        }

        match &file_intercom.device {
            Some(name) if name.trim().is_empty() => {
                return Err(String::from(
                    "intercom device must not be empty, leave it out to use the default sound device",
                ));
            }
            Some(name) => device = Some(name.trim().to_string()),
            None => {}
        }

        if let Some(text) = &file_intercom.name {
            name = Some(check_buzz_name(text)?);
        }

        if let Some(percent) = file_intercom.buzz_volume {
            buzz_volume_percent = check_buzz_volume(percent)?;
        }

        if let Some(text) = &file_intercom.longest_talk {
            longest_talk = check_longest_talk(text)?;
        }
    }

    allowed.sort();
    allowed.dedup();
    if allowed.is_empty() {
        return Err(String::from(
            "intercom plays sound from nobody, give an intercom tile a peer or list addresses in intercom allow",
        ));
    }

    Ok(Some(IntercomSettings::new(
        listen,
        allowed,
        device.as_deref(),
        name,
        buzz_volume_percent,
        longest_talk,
        peer_names(tile_labels, tile_peers),
    )))
}

// What a panel is called when it talks to this one: the label of the first tile that has its address as a peer
// `tile_labels` and `tile_peers` have one entry for each tile
fn peer_names(tile_labels: &[String], tile_peers: &[Option<SocketAddr>]) -> Vec<(IpAddr, String)> {
    let mut names: Vec<(IpAddr, String)> = Vec::new();

    for (label, peer) in tile_labels.iter().zip(tile_peers) {
        let Some(peer) = peer else {
            continue;
        };

        let mut known = false;
        for (address, _) in &names {
            if *address == peer.ip() {
                known = true;
            }
        }
        if !known {
            names.push((peer.ip(), label.clone()));
        }
    }

    names
}

// How loud the buzzer is, in percent, 0 would be no buzzer at all
fn check_buzz_volume(percent: u32) -> Result<u8, String> {
    if !(1..=100).contains(&percent) {
        return Err(format!(
            "intercom buzz_volume is {percent}, use a percent from 1 to 100"
        ));
    }

    Ok(percent as u8)
}

// How long one talk or buzz may last, a minute when the file says nothing
fn check_longest_talk(text: &str) -> Result<Duration, String> {
    let longest = match parse_range(text) {
        Ok(longest) => longest,
        Err(error) => return Err(format!("intercom longest_talk {error}")),
    };

    if longest > MOST_LONGEST_TALK {
        return Err(format!(
            "intercom longest_talk \"{}\" is too long, use at most 10m",
            text.trim()
        ));
    }

    Ok(longest)
}

// How long the microphone stays on after the finger came up, 1s when the file says nothing
// It is in milliseconds or seconds, 0ms is no waiting at all
fn build_hold_over(file_intercom: Option<&FileIntercom>) -> Result<Duration, String> {
    let text = match file_intercom {
        Some(FileIntercom {
            hold_over: Some(text),
            ..
        }) => text,
        _ => return Ok(TALK_HOLD_OVER),
    };

    let text = text.trim();
    let (number_text, milliseconds_per_unit) = if let Some(number) = text.strip_suffix("ms") {
        (number, 1)
    } else if let Some(number) = text.strip_suffix('s') {
        (number, 1000)
    } else {
        return Err(format!(
            "intercom hold_over \"{text}\" needs a unit, use ms or s like 500ms"
        ));
    };

    let Ok(number) = number_text.trim().parse::<u64>() else {
        return Err(format!(
            "intercom hold_over \"{text}\" is not a whole number of milliseconds or seconds"
        ));
    };

    let milliseconds = number.saturating_mul(milliseconds_per_unit);
    if milliseconds > MOST_HOLD_OVER.as_millis() as u64 {
        return Err(format!(
            "intercom hold_over \"{text}\" is too long, use at most 5s"
        ));
    }

    Ok(Duration::from_millis(milliseconds))
}

// The name a buzz carries, which is drawn on the screen of the panel that is buzzed
fn check_buzz_name(text: &str) -> Result<String, String> {
    let name = text.trim();

    if name.is_empty() {
        return Err(String::from(
            "intercom name must not be empty, leave it out to use the name of the machine",
        ));
    }
    if name.len() > MOST_NAME_BYTES {
        return Err(format!(
            "intercom name \"{name}\" is too long, use at most {MOST_NAME_BYTES} bytes"
        ));
    }
    if name.chars().any(char::is_control) {
        return Err(String::from(
            "intercom name must be plain text, with no control characters",
        ));
    }

    Ok(name.to_string())
}

// The dark theme, with the colors the file names changed
fn build_theme(file_theme: Option<&FileTheme>) -> Result<Theme, String> {
    let mut theme = Theme::dark();
    let Some(file_theme) = file_theme else {
        return Ok(theme);
    };

    // in the order of Theme::COLOR_NAMES
    let chosen = [
        &file_theme.background,
        &file_theme.card,
        &file_theme.card_pressed,
        &file_theme.text,
        &file_theme.text_muted,
        &file_theme.nav_bar,
        &file_theme.nav_active,
        &file_theme.graph_line,
        &file_theme.toggle_on,
        &file_theme.toggle_off,
        &file_theme.buzz_background,
        &file_theme.buzz_text,
        &file_theme.intercom_background,
        &file_theme.intercom_text,
        &file_theme.graph_range,
    ];

    for (color_name, hex) in Theme::COLOR_NAMES.into_iter().zip(chosen) {
        if let Some(hex) = hex {
            theme = theme.with_color(color_name, hex)?;
        }
    }
    Ok(theme)
}

// The version is a short name for this edition of the file, like "7" or "summer"
// It is shown on the screen, in the Zugpanel info tile, so it is kept short and plain
fn build_version(version: &str) -> Result<String, String> {
    let version = version.trim();

    if version.is_empty() {
        return Err(String::from(
            "version must not be empty, give the file a version like \"1\"",
        ));
    }

    if version.chars().count() > MAX_VERSION_LENGTH {
        return Err(format!(
            "version \"{version}\" is longer than {MAX_VERSION_LENGTH} characters"
        ));
    }

    if version.chars().any(char::is_control) {
        return Err(String::from("version must be a single line of plain text"));
    }

    Ok(version.to_string())
}

fn build_metrics(file_metrics: Option<&FileMetrics>) -> Result<Option<MetricsConfig>, String> {
    let Some(file_metrics) = file_metrics else {
        return Ok(None);
    };

    if file_metrics.listen.trim().is_empty() {
        return Err(String::from("metrics needs an address to listen on"));
    }

    let device = match &file_metrics.device {
        Some(device) if device.trim().is_empty() => {
            return Err(String::from("metrics device name must not be empty"));
        }
        Some(device) => Some(device.clone()),
        None => None,
    };

    Ok(Some(MetricsConfig {
        listen: file_metrics.listen.clone(),
        device,
    }))
}

// How a tile is named in error messages
fn describe_tile(tile_number: usize, tile: &FileTile) -> String {
    format!("tile {tile_number} ({})", tile.label)
}

// Setup widget
fn build_widget(
    tile_name: &str,
    tile: &FileTile,
    source_can_load_history: bool,
) -> Result<Widget, String> {
    if tile.step.is_some() && !matches!(tile.widget, FileWidget::Dimmer) {
        let message = format!("{tile_name}: step is for a dimmer, it needs widget: dimmer");
        return Err(message);
    }

    if tile.peer.is_some() && !matches!(tile.widget, FileWidget::Intercom | FileWidget::Buzz) {
        let message = format!(
            "{tile_name}: peer is for an intercom or buzz tile, it needs widget: intercom or widget: buzz"
        );
        return Err(message);
    }

    if tile.hours.is_some() && !matches!(tile.widget, FileWidget::Clock) {
        let message = format!("{tile_name}: hours is for a clock tile, it needs widget: clock");
        return Err(message);
    }

    if let Some(hours) = tile.hours
        && hours != 12
        && hours != 24
    {
        let message = format!("{tile_name}: hours is {hours}, use 12 or 24");
        return Err(message);
    }

    if tile.text.is_some() && !matches!(tile.widget, FileWidget::Text) {
        let message = format!("{tile_name}: text is for a text tile, it needs widget: text");
        return Err(message);
    }

    match tile.widget {
        FileWidget::Value => {
            if tile.graph.is_some() {
                let message = format!("{tile_name}: graph options need widget: graph");
                return Err(message);
            }

            Ok(Widget::Value)
        }
        FileWidget::Graph => {
            let options =
                build_graph_options(tile_name, tile.graph.as_ref(), source_can_load_history)?;
            Ok(Widget::LineGraph(options))
        }
        FileWidget::Toggle => {
            if tile.graph.is_some() {
                let message = format!("{tile_name}: graph options need widget: graph");
                return Err(message);
            }

            Ok(Widget::Toggle)
        }
        FileWidget::Lock => {
            if tile.graph.is_some() {
                let message = format!("{tile_name}: graph options need widget: graph");
                return Err(message);
            }

            Ok(Widget::Lock)
        }
        FileWidget::Climate => {
            if tile.graph.is_some() {
                let message = format!("{tile_name}: graph options need widget: graph");
                return Err(message);
            }

            Ok(Widget::Climate)
        }
        FileWidget::Dimmer => {
            if tile.graph.is_some() {
                let message = format!("{tile_name}: graph options need widget: graph");
                return Err(message);
            }
            // checked here, so a step that is no good is found even before the source is built
            build_dimmer_step(tile_name, tile)?;

            Ok(Widget::Dimmer)
        }
        FileWidget::ZugpanelInfo => {
            if tile.graph.is_some() {
                let message = format!("{tile_name}: graph options need widget: graph");
                return Err(message);
            }

            Ok(Widget::ZugpanelInfo)
        }
        FileWidget::System => {
            if tile.graph.is_some() {
                let message = format!("{tile_name}: graph options need widget: graph");
                return Err(message);
            }

            Ok(Widget::System)
        }
        FileWidget::Network => {
            if tile.graph.is_some() {
                let message = format!("{tile_name}: graph options need widget: graph");
                return Err(message);
            }

            Ok(Widget::Network)
        }
        FileWidget::Log => {
            if tile.graph.is_some() {
                let message = format!("{tile_name}: graph options need widget: graph");
                return Err(message);
            }

            Ok(Widget::Log)
        }
        FileWidget::Hardware => {
            if tile.graph.is_some() {
                let message = format!("{tile_name}: graph options need widget: graph");
                return Err(message);
            }

            Ok(Widget::Hardware)
        }
        FileWidget::Text => {
            if tile.graph.is_some() {
                let message = format!("{tile_name}: graph options need widget: graph");
                return Err(message);
            }
            let has_text = tile
                .text
                .as_deref()
                .is_some_and(|text| !text.trim().is_empty());
            if !has_text {
                let message = format!("{tile_name}: a text tile needs a text");
                return Err(message);
            }

            Ok(Widget::Text)
        }
        FileWidget::Sleep => {
            if tile.graph.is_some() {
                let message = format!("{tile_name}: graph options need widget: graph");
                return Err(message);
            }

            Ok(Widget::Sleep)
        }
        FileWidget::Intercom => {
            if tile.graph.is_some() {
                let message = format!("{tile_name}: graph options need widget: graph");
                return Err(message);
            }

            Ok(Widget::Intercom)
        }
        FileWidget::Buzz => {
            if tile.graph.is_some() {
                let message = format!("{tile_name}: graph options need widget: graph");
                return Err(message);
            }

            Ok(Widget::Buzz)
        }
        FileWidget::ScreenInfo => {
            if tile.graph.is_some() {
                let message = format!("{tile_name}: graph options need widget: graph");
                return Err(message);
            }

            Ok(Widget::ScreenInfo)
        }
        FileWidget::Clock => {
            if tile.graph.is_some() {
                let message = format!("{tile_name}: graph options need widget: graph");
                return Err(message);
            }

            Ok(Widget::Clock)
        }
        FileWidget::Events => {
            if tile.graph.is_some() {
                let message = format!("{tile_name}: graph options need widget: graph");
                return Err(message);
            }

            Ok(Widget::Events)
        }
    }
}

// What tapping a tile does, only a toggle or a lock tile does anything
fn build_action(
    tile_number: usize,
    tile: &FileTile,
    file_sources: &BTreeMap<String, FileSource>,
    home_assistant_token: Option<&str>,
) -> Result<Option<Box<dyn ToggleAction>>, String> {
    let (what, is_lock) = match tile.widget {
        FileWidget::Toggle => ("a toggle", false),
        FileWidget::Lock => ("a lock", true),
        _ => return Ok(None),
    };

    let tile_name = describe_tile(tile_number, tile);

    // the source was already checked to exist when it was built
    let Some(FileSource::HomeAssistant { url, ca_cert, .. }) = file_sources.get(&tile.source)
    else {
        let message = format!("{tile_name}: {what} needs a home assistant source");
        return Err(message);
    };
    let Some(entity) = &tile.entity else {
        let message = format!("{tile_name}: {what} with no entity");
        return Err(message);
    };
    let Some(token) = home_assistant_token else {
        let message =
            format!("{tile_name}: environment variable {HOME_ASSISTANT_TOKEN_VARIABLE} is not set");
        return Err(message);
    };

    if is_lock {
        // a lock opens a door, so an entity that is not a lock is refused
        if !entity.starts_with("lock.") {
            let message = format!("{tile_name}: a lock needs a lock. entity, not {entity}");
            return Err(message);
        }

        let mut lock = HomeAssistantLock::new(url, token, entity);
        if let Some(path) = ca_cert_path(&tile_name, ca_cert)? {
            lock = lock
                .with_ca_cert(path)
                .map_err(|message| format!("{tile_name}: {message}"))?;
        }
        return Ok(Some(Box::new(lock)));
    }

    let mut toggle = HomeAssistantToggle::new(url, token, entity);
    if let Some(path) = ca_cert_path(&tile_name, ca_cert)? {
        toggle = toggle
            .with_ca_cert(path)
            .map_err(|message| format!("{tile_name}: {message}"))?;
    }

    Ok(Some(Box::new(toggle)))
}

// What a Zugpanel info, system, network, hardware, log, text or clock tile is given instead of a source
// The tile shows numbers of the panel itself and needs nothing from outside
// The answer only makes the screen redraw each time the sources are asked, so the numbers stay fresh
struct PanelSource {
    label: String,
}

impl CurrentValueSource for PanelSource {
    fn current_value(&self) -> Result<Reading, String> {
        Ok(Reading {
            label: self.label.clone(),
            value: 0.0,
            unit: None,
            control: None,
        })
    }
}

// `kind` names the widget in the error, like "zugpanel_info"
fn build_panel_source(
    tile_name: &str,
    tile: &FileTile,
    kind: &str,
) -> Result<Box<dyn CurrentValueSource>, String> {
    let settings_it_does_not_have = [
        ("source", !tile.source.trim().is_empty()),
        ("entity", tile.entity.is_some()),
        ("query", tile.query.is_some()),
        ("history_query", tile.history_query.is_some()),
        ("unit", tile.unit.is_some()),
    ];

    for (name, is_set) in settings_it_does_not_have {
        if is_set {
            let article = if kind.starts_with('i') { "an" } else { "a" };
            let message = format!("{tile_name}: {article} {kind} tile has no {name}, remove it");
            return Err(message);
        }
    }

    Ok(Box::new(PanelSource {
        label: tile.label.clone(),
    }))
}

// How many percent a press of a button changes a dimmer by
fn build_dimmer_step(tile_name: &str, tile: &FileTile) -> Result<f64, String> {
    let step = tile.step.unwrap_or(DEFAULT_DIMMER_STEP);

    if !step.is_finite() || step <= 0.0 || step > 100.0 {
        let message = format!("{tile_name}: step must be more than 0 and at most 100 percent");
        return Err(message);
    }

    Ok(step)
}

// What the buttons of a thermostat or a dimmer do, only those tiles have any
fn build_target_action(
    tile_number: usize,
    tile: &FileTile,
    file_sources: &BTreeMap<String, FileSource>,
    home_assistant_token: Option<&str>,
) -> Result<Option<Box<dyn TargetAction>>, String> {
    let is_dimmer = matches!(tile.widget, FileWidget::Dimmer);
    if !is_dimmer && !matches!(tile.widget, FileWidget::Climate) {
        return Ok(None);
    }

    let tile_name = describe_tile(tile_number, tile);
    let kind = if is_dimmer {
        "a dimmer"
    } else {
        "a thermostat"
    };

    // the source was already checked to exist when it was built
    let Some(FileSource::HomeAssistant { url, ca_cert, .. }) = file_sources.get(&tile.source)
    else {
        let message = format!("{tile_name}: {kind} needs a home assistant source");
        return Err(message);
    };
    let Some(entity) = &tile.entity else {
        let message = format!("{tile_name}: {kind} with no entity");
        return Err(message);
    };
    let Some(token) = home_assistant_token else {
        let message =
            format!("{tile_name}: environment variable {HOME_ASSISTANT_TOKEN_VARIABLE} is not set");
        return Err(message);
    };

    let mut target = if is_dimmer {
        HomeAssistantTarget::dimmer(url, token, entity)
    } else {
        HomeAssistantTarget::new(url, token, entity)
    };
    if let Some(path) = ca_cert_path(&tile_name, ca_cert)? {
        target = target
            .with_ca_cert(path)
            .map_err(|message| format!("{tile_name}: {message}"))?;
    }

    Ok(Some(Box::new(target)))
}

fn build_graph_options(
    tile_name: &str,
    file_graph: Option<&FileGraph>,
    source_can_load_history: bool,
) -> Result<GraphOptions, String> {
    let Some(file_graph) = file_graph else {
        let message =
            format!("{tile_name}: a graph tile needs graph options with a history, local or query");
        return Err(message);
    };

    let Some(file_history) = &file_graph.history else {
        let message = format!("{tile_name}: graph needs a history, use local or query");
        return Err(message);
    };
    let history = match file_history {
        FileHistory::Local => History::Local,
        FileHistory::Query => {
            if !source_can_load_history {
                let message = format!(
                    "{tile_name}: graph history: query needs a prometheus source, or a postgres tile with a history_query, use history: local"
                );
                return Err(message);
            }
            History::Query
        }
    };

    let mut options = GraphOptions {
        history,
        ..GraphOptions::default()
    };

    if let Some(range_text) = &file_graph.range {
        options.range = parse_range(range_text)
            .map_err(|reason| format!("{tile_name}: graph range: {reason}"))?;
    }

    for (name, value) in [("min", file_graph.min), ("max", file_graph.max)] {
        if let Some(value) = value
            && !value.is_finite()
        {
            let message = format!("{tile_name}: graph {name} must be a number");
            return Err(message);
        }
    }

    if let (Some(min), Some(max)) = (file_graph.min, file_graph.max)
        && min >= max
    {
        let message = format!("{tile_name}: graph min must be less than max");
        return Err(message);
    }
    options.min = file_graph.min;
    options.max = file_graph.max;

    if let Some(file_scale) = &file_graph.scale {
        options.scale = match file_scale {
            FileScale::Linear => Scale::Linear,
        };
    }

    Ok(options)
}

// Reads a span of time like 30s, 15m or 2h
fn parse_range(text: &str) -> Result<Duration, String> {
    let text = text.trim();

    let (number_text, seconds_per_unit) = if let Some(number) = text.strip_suffix('s') {
        (number, 1)
    } else if let Some(number) = text.strip_suffix('m') {
        (number, 60)
    } else if let Some(number) = text.strip_suffix('h') {
        (number, 60 * 60)
    } else {
        let message = format!("\"{text}\" needs a unit, use s, m or h like 15m");
        return Err(message);
    };

    let Ok(number) = number_text.trim().parse::<u64>() else {
        let message = format!("\"{text}\" is not a whole number of seconds, minutes or hours");
        return Err(message);
    };

    if number == 0 {
        return Err(String::from("must be longer than zero"));
    }

    let Some(total_seconds) = number.checked_mul(seconds_per_unit) else {
        let message = format!("\"{text}\" is too large");
        return Err(message);
    };

    Ok(Duration::from_secs(total_seconds))
}

// Setup datasource
fn build_source(
    tile_number: usize,
    tile: &FileTile,
    file_sources: &BTreeMap<String, FileSource>,
    home_assistant_token: Option<&str>,
    postgres_password: Option<&str>,
    ntfy_token: Option<&str>,
) -> Result<Box<dyn CurrentValueSource>, String> {
    let tile_name = describe_tile(tile_number, tile);

    match tile.widget {
        FileWidget::ZugpanelInfo => return build_panel_source(&tile_name, tile, "zugpanel_info"),
        FileWidget::System => return build_panel_source(&tile_name, tile, "system"),
        FileWidget::Network => return build_panel_source(&tile_name, tile, "network"),
        FileWidget::Log => return build_panel_source(&tile_name, tile, "log"),
        FileWidget::Hardware => return build_panel_source(&tile_name, tile, "hardware"),
        FileWidget::Text => return build_panel_source(&tile_name, tile, "text"),
        FileWidget::Sleep => return build_panel_source(&tile_name, tile, "sleep"),
        FileWidget::Intercom => return build_panel_source(&tile_name, tile, "intercom"),
        FileWidget::Buzz => return build_panel_source(&tile_name, tile, "buzz"),
        FileWidget::ScreenInfo => return build_panel_source(&tile_name, tile, "screen"),
        FileWidget::Clock => return build_panel_source(&tile_name, tile, "clock"),
        _ => {}
    }

    if tile.source.trim().is_empty() {
        let defined_names: Vec<&str> = file_sources.keys().map(String::as_str).collect();
        let message = format!(
            "{tile_name}: needs a source, defined sources: {}",
            defined_names.join(", ")
        );
        return Err(message);
    }

    let Some(file_source) = file_sources.get(&tile.source) else {
        let defined_names: Vec<&str> = file_sources.keys().map(String::as_str).collect();
        let message = format!(
            "{tile_name}: source \"{}\" is not defined, defined sources: {}",
            tile.source,
            defined_names.join(", ")
        );
        return Err(message);
    };

    // an events tile shows notices and nothing else shows them, so the two go together
    let is_events_tile = matches!(tile.widget, FileWidget::Events);
    let is_ntfy_source = matches!(file_source, FileSource::Ntfy { .. });
    if is_events_tile && !is_ntfy_source {
        let message = format!("{tile_name}: an events tile needs an ntfy source");
        return Err(message);
    }
    if is_ntfy_source && !is_events_tile {
        let message = format!("{tile_name}: an ntfy source is for widget: events");
        return Err(message);
    }

    match file_source {
        FileSource::HomeAssistant { url, ca_cert, .. } => {
            let Some(entity) = &tile.entity else {
                let message = format!("{tile_name}: a home assistant tile with no entity");
                return Err(message);
            };
            if tile.query.is_some() {
                let message = format!("{tile_name}: a home assistant tile with no query");
                return Err(message);
            }
            // a thermostat has no unit of its own, the one here is used when it does not report one
            let is_thermostat = matches!(tile.widget, FileWidget::Climate);
            if tile.unit.is_some() && !is_thermostat {
                let message = format!(
                    "{tile_name}: a home assistant tile gets its unit from the entity, remove unit"
                );
                return Err(message);
            }
            if tile.history_query.is_some() {
                let message = format!(
                    "{tile_name}: history_query is for a postgres source, a home assistant tile has no history_query"
                );
                return Err(message);
            }
            let Some(token) = home_assistant_token else {
                let message = format!(
                    "{tile_name}: environment variable {HOME_ASSISTANT_TOKEN_VARIABLE} is not set"
                );
                return Err(message);
            };

            let mut source = if matches!(tile.widget, FileWidget::Dimmer) {
                HomeAssistantSource::dimmer(
                    url,
                    token,
                    entity,
                    &tile.label,
                    build_dimmer_step(&tile_name, tile)?,
                )
            } else if is_thermostat {
                HomeAssistantSource::climate(url, token, entity, &tile.label, tile.unit.as_deref())
            } else {
                HomeAssistantSource::new(url, token, entity, &tile.label)
            };
            if let Some(path) = ca_cert_path(&tile_name, ca_cert)? {
                source = source
                    .with_ca_cert(path)
                    .map_err(|message| format!("{tile_name}: {message}"))?;
            }

            Ok(Box::new(source))
        }

        FileSource::Prometheus { url, ca_cert, .. } => {
            let Some(query) = &tile.query else {
                let message = format!("{tile_name}: a prometheus tile needs a query");
                return Err(message);
            };
            if tile.entity.is_some() {
                let message = format!("{tile_name}: a prometheus tile has no entity");
                return Err(message);
            }
            if tile.history_query.is_some() {
                let message = format!(
                    "{tile_name}: history_query is for a postgres source, a prometheus tile loads history from its query"
                );
                return Err(message);
            }

            let mut source = PrometheusSource::new(url, query, &tile.label, tile.unit.as_deref());
            if let Some(path) = ca_cert_path(&tile_name, ca_cert)? {
                source = source
                    .with_ca_cert(path)
                    .map_err(|message| format!("{tile_name}: {message}"))?;
            }

            Ok(Box::new(source))
        }

        FileSource::Postgres { url, ca_cert, .. } => {
            let Some(query) = &tile.query else {
                let message = format!("{tile_name}: a postgres tile needs a query");
                return Err(message);
            };
            if query.trim().is_empty() {
                let message = format!("{tile_name}: the query is empty");
                return Err(message);
            }
            if tile.entity.is_some() {
                let message = format!("{tile_name}: a postgres tile has no entity");
                return Err(message);
            }
            if let Some(history_query) = &tile.history_query
                && history_query.trim().is_empty()
            {
                let message = format!("{tile_name}: the history_query is empty");
                return Err(message);
            }

            let mut source = PostgresSource::new(
                url,
                postgres_password,
                query,
                tile.history_query.as_deref(),
                &tile.label,
                tile.unit.as_deref(),
            )
            .map_err(|message| format!("{tile_name}: {message}"))?;

            if let Some(path) = ca_cert_path(&tile_name, ca_cert)? {
                source = source
                    .with_ca_cert(path)
                    .map_err(|message| format!("{tile_name}: {message}"))?;
            }

            Ok(Box::new(source))
        }

        FileSource::Ntfy {
            url,
            topics,
            ca_cert,
            ..
        } => {
            let settings_it_does_not_have = [
                ("entity", tile.entity.is_some()),
                ("query", tile.query.is_some()),
                ("history_query", tile.history_query.is_some()),
                ("unit", tile.unit.is_some()),
            ];
            for (name, is_set) in settings_it_does_not_have {
                if is_set {
                    let message = format!("{tile_name}: an events tile has no {name}, remove it");
                    return Err(message);
                }
            }

            let mut source = NtfySource::new(url, topics, ntfy_token)
                .map_err(|message| format!("{tile_name}: {message}"))?;
            if let Some(path) = ca_cert_path(&tile_name, ca_cert)? {
                source = source
                    .with_ca_cert(path)
                    .map_err(|message| format!("{tile_name}: {message}"))?;
            }

            Ok(Box::new(source))
        }
    }
}

// The file of the certificate authority a source names, `None` when it names none
// A ca_cert with nothing in it is a mistake, it would otherwise quietly mean the public authorities
fn ca_cert_path<'a>(
    tile_name: &str,
    ca_cert: &'a Option<String>,
) -> Result<Option<&'a str>, String> {
    let Some(path) = ca_cert else {
        return Ok(None);
    };

    let path = path.trim();
    if path.is_empty() {
        let message = format!("{tile_name}: the ca_cert of the source is empty");
        return Err(message);
    }

    Ok(Some(path))
}

// Config YAML structure

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct FileConfig {
    // names this edition of the file, shown in the nav bar so a change can be seen to have arrived
    version: String,
    #[serde(default)]
    layout: FileLayout,
    // how often the tiles are asked for a value unless their source or they say otherwise, like 10s
    poll_interval: Option<String>,
    metrics: Option<FileMetrics>,
    display: Option<FileDisplay>,
    // the panel can talk to other panels and play what they say, left out when there is no intercom tile
    intercom: Option<FileIntercom>,
    // colors to change from the dark theme, each one like #ffbe3c
    theme: Option<FileTheme>,
    // a config of only Zugpanel info, system, network, hardware, log and text tiles needs none
    #[serde(default)]
    sources: BTreeMap<String, FileSource>,
    // a plain list of tiles, or pages that each have their own tiles, one of the two
    tiles: Option<Vec<FileTile>>,
    pages: Option<Vec<FilePage>>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct FileIntercom {
    // where to listen, like 0.0.0.0:5004, the port is 5004 when it is left out
    listen: Option<String>,
    // addresses to play sound from besides the peers of the tiles, like 192.168.1.50
    allow: Option<Vec<String>>,
    // the sound device for arecord and aplay, like plughw:1,0, the default device when it is left out
    device: Option<String>,
    // the name this panel gives when it buzzes another, the name of the machine when it is left out
    name: Option<String>,
    // how loud the buzzer of this panel is when it is buzzed, 1 to 100 percent, 37 when it is left out
    buzz_volume: Option<u32>,
    // how long one talk or buzz may last, like 30s or 2m, a minute when it is left out
    longest_talk: Option<String>,
    // how long the microphone stays on after the finger came up, like 500ms or 2s, 1s when it is left out
    hold_over: Option<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct FilePage {
    name: String,
    tiles: Vec<FileTile>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct FileDisplay {
    framebuffer: Option<String>,
    // how long without a touch before the screen sleeps, like 10m
    sleep_after: Option<String>,
}

// a color that is there must be text, so "text: #fff" (a comment in yaml, which leaves nothing) is an error
// and not a color that is quietly left at its default
fn color_text<'de, D>(deserializer: D) -> Result<Option<String>, D::Error>
where
    D: serde::Deserializer<'de>,
{
    String::deserialize(deserializer).map(Some)
}

// the names are those of Theme::COLOR_NAMES
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct FileTheme {
    #[serde(default, deserialize_with = "color_text")]
    background: Option<String>,
    #[serde(default, deserialize_with = "color_text")]
    card: Option<String>,
    #[serde(default, deserialize_with = "color_text")]
    card_pressed: Option<String>,
    #[serde(default, deserialize_with = "color_text")]
    text: Option<String>,
    #[serde(default, deserialize_with = "color_text")]
    text_muted: Option<String>,
    #[serde(default, deserialize_with = "color_text")]
    nav_bar: Option<String>,
    #[serde(default, deserialize_with = "color_text")]
    nav_active: Option<String>,
    #[serde(default, deserialize_with = "color_text")]
    graph_line: Option<String>,
    #[serde(default, deserialize_with = "color_text")]
    toggle_on: Option<String>,
    #[serde(default, deserialize_with = "color_text")]
    toggle_off: Option<String>,
    #[serde(default, deserialize_with = "color_text")]
    buzz_background: Option<String>,
    #[serde(default, deserialize_with = "color_text")]
    buzz_text: Option<String>,
    #[serde(default, deserialize_with = "color_text")]
    intercom_background: Option<String>,
    #[serde(default, deserialize_with = "color_text")]
    intercom_text: Option<String>,
    #[serde(default, deserialize_with = "color_text")]
    graph_range: Option<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct FileMetrics {
    listen: String,
    device: Option<String>,
}

#[derive(Deserialize, Default)]
#[serde(deny_unknown_fields)]
struct FileLayout {
    // what is left out is picked by the screen, from what fits its size
    columns: Option<usize>,
    rows: Option<usize>,
    // how many seconds each page is shown before the next one, left out for no rotation
    rotate_seconds: Option<u64>,
}

#[derive(Deserialize)]
#[serde(tag = "kind", rename_all = "lowercase", deny_unknown_fields)]
enum FileSource {
    HomeAssistant {
        url: String,
        poll_interval: Option<String>,
        // a file with the certificate authority that signed the certificate of the server, for a private one
        ca_cert: Option<String>,
    },
    Prometheus {
        url: String,
        poll_interval: Option<String>,
        ca_cert: Option<String>,
    },
    Postgres {
        url: String,
        poll_interval: Option<String>,
        ca_cert: Option<String>,
    },
    Ntfy {
        url: String,
        // the topics to read, at least one
        topics: Vec<String>,
        poll_interval: Option<String>,
        ca_cert: Option<String>,
    },
}

#[derive(Deserialize, Default)]
#[serde(rename_all = "lowercase")]
enum FileWidget {
    #[default]
    Value,
    Graph,
    Toggle,
    Lock,
    Climate,
    Dimmer,
    #[serde(rename = "zugpanel_info")]
    ZugpanelInfo,
    System,
    Network,
    Log,
    Hardware,
    Text,
    Sleep,
    Intercom,
    Buzz,
    #[serde(rename = "screen")]
    ScreenInfo,
    Clock,
    Events,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct FileGraph {
    history: Option<FileHistory>,
    range: Option<String>,
    min: Option<f64>,
    max: Option<f64>,
    scale: Option<FileScale>,
}

#[derive(Deserialize)]
#[serde(rename_all = "lowercase")]
enum FileHistory {
    Local,
    Query,
}

#[derive(Deserialize)]
#[serde(rename_all = "lowercase")]
enum FileScale {
    Linear,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct FileTile {
    label: String,
    // a Zugpanel info, system, network, hardware, log, text or clock tile has no source, every other tile needs one
    #[serde(default)]
    source: String,
    #[serde(default)]
    widget: FileWidget,
    graph: Option<FileGraph>,
    entity: Option<String>,
    query: Option<String>,
    // postgres only, the query that gives the past values for a graph
    history_query: Option<String>,
    unit: Option<String>,
    // how often this tile is asked for a value, like 30s, it wins over its source and the whole file
    poll_interval: Option<String>,
    // a dimmer only, how many percent a press of a button changes the brightness by
    step: Option<f64>,
    // a text tile only, what it says
    text: Option<String>,
    // an intercom or buzz tile only, the panel it talks to, like 192.168.1.50 or 192.168.1.50:5004
    peer: Option<String>,
    // a clock tile only, 12 for 3:30 PM or 24 for 15:30, which is what it shows when this is left out
    hours: Option<u32>,
}
