//! Lets a zugpanel report performance and health metrics, so you could observe many panels at once.
//!
//! By default these are disabled, and when enabled, nothing sends these metrics anywhere.
//! The metrics are just exposed via http for collection by prometheus.
//!
//! If you would like to enable these metrics, use this config setting:
//!
//! ```yaml
//! metrics:
//!   listen: 0.0.0.0:8082
//! ```
//!
//! You can then view them at http://yourzugpanelip:8082/metrics

use std::borrow::Cow;
use std::sync::Arc;
use std::thread;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use prometheus_client::encoding::text::encode;
use prometheus_client::metrics::counter::Counter;
use prometheus_client::metrics::family::Family;
use prometheus_client::metrics::gauge::Gauge;
use prometheus_client::metrics::histogram::{Histogram, exponential_buckets};
use prometheus_client::metrics::info::Info;
use prometheus_client::registry::Registry;
use tiny_http::{Header, Method, Response, Server};

const METRICS_PATH: &str = "/metrics";
const METRICS_CONTENT_TYPE: &str = "application/openmetrics-text; version=1.0.0; charset=utf-8";

// every metric name starts with this
const METRIC_PREFIX: &str = "zugpanel";

type Labels = Vec<(String, String)>;

/// Which kind of request a source fetch was
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FetchKind {
    /// The current value
    Value,
    /// The past values for a graph
    History,
}

impl FetchKind {
    fn as_text(self) -> &'static str {
        match self {
            FetchKind::Value => "value",
            FetchKind::History => "history",
        }
    }
}

/// The metrics for one running panel, cheap to clone and hand to any thread
#[derive(Clone)]
pub struct Metrics {
    registry: Arc<Registry>,
    metrics: MetricSet,
}

#[derive(Clone)]
struct MetricSet {
    frames: Counter,
    render_seconds: Histogram,
    frame_write_seconds: Histogram,
    frame_convert_seconds: Histogram,
    device_write_seconds: Histogram,
    display_width: Gauge,
    display_height: Gauge,
    fetch_seconds: Family<Labels, Histogram, fn() -> Histogram>,
    fetch_errors: Family<Labels, Counter>,
    last_success_seconds: Family<Labels, Gauge>,
    config_loaded: Family<Labels, Gauge>,
    config_reload_failed: Gauge,
}

impl Metrics {
    /// Creates the metrics for a zugpanel
    ///
    /// `device` is added to every metric as a label so several panels can be told apart
    /// `model` is what the hardware is, like a Raspberry Pi model
    /// `build` is the name of the build, like a git commit, and `built` is when it was made
    pub fn new(device: &str, model: &str, build: &str, built: &str) -> Self {
        let device_labels = [(Cow::Borrowed("device"), Cow::Owned(device.to_string()))];
        let mut registry =
            Registry::with_prefix_and_labels(METRIC_PREFIX, device_labels.into_iter());

        let metrics = MetricSet {
            frames: Counter::default(),
            render_seconds: Histogram::new(exponential_buckets(0.001, 2.0, 12)),
            frame_write_seconds: Histogram::new(exponential_buckets(0.001, 2.0, 12)),
            frame_convert_seconds: Histogram::new(exponential_buckets(0.001, 2.0, 12)),
            device_write_seconds: Histogram::new(exponential_buckets(0.001, 2.0, 12)),
            display_width: Gauge::default(),
            display_height: Gauge::default(),
            fetch_seconds: Family::new_with_constructor(new_fetch_histogram),
            fetch_errors: Family::default(),
            last_success_seconds: Family::default(),
            config_loaded: Family::default(),
            config_reload_failed: Gauge::default(),
        };

        // an info metric is always 1, the facts are in its labels
        let build_info = Info::new(vec![
            (
                String::from("version"),
                String::from(env!("CARGO_PKG_VERSION")),
            ),
            (String::from("os"), String::from(std::env::consts::OS)),
            (String::from("arch"), String::from(std::env::consts::ARCH)),
            (String::from("model"), model.to_string()),
            (String::from("build"), build.to_string()),
            (String::from("built"), built.to_string()),
        ]);
        registry.register(
            "build",
            "Version, build and hardware of this panel",
            build_info,
        );

        let start_time: Gauge = Gauge::default();
        start_time.set(unix_seconds());
        registry.register(
            "start_time_seconds",
            "When the panel started, in unix seconds",
            start_time,
        );

        registry.register("frames", "Frames drawn", metrics.frames.clone());
        registry.register(
            "render_seconds",
            "How long drawing a frame took",
            metrics.render_seconds.clone(),
        );
        registry.register(
            "frame_write_seconds",
            "How long converting a frame and writing it to the screen took",
            metrics.frame_write_seconds.clone(),
        );
        registry.register(
            "frame_convert_seconds",
            "How long turning a frame into the pixel format of the screen took, part of the frame write",
            metrics.frame_convert_seconds.clone(),
        );
        registry.register(
            "device_write_seconds",
            "How long writing a converted frame to the screen device took, part of the frame write",
            metrics.device_write_seconds.clone(),
        );
        registry.register(
            "display_width_pixels",
            "Width of the display",
            metrics.display_width.clone(),
        );
        registry.register(
            "display_height_pixels",
            "Height of the display",
            metrics.display_height.clone(),
        );
        registry.register(
            "source_fetch_seconds",
            "How long asking a data source took",
            metrics.fetch_seconds.clone(),
        );
        registry.register(
            "source_fetch_errors",
            "Requests to a data source that failed",
            metrics.fetch_errors.clone(),
        );
        registry.register(
            "source_last_success_seconds",
            "When a data source last answered, in unix seconds",
            metrics.last_success_seconds.clone(),
        );
        registry.register(
            "config_loaded",
            "The config this panel runs, named by the fingerprint of its file",
            metrics.config_loaded.clone(),
        );
        registry.register(
            "config_reload_failed",
            "1 when the config file changed and the new one could not be loaded, the panel then keeps the old one",
            metrics.config_reload_failed.clone(),
        );

        Self {
            registry: Arc::new(registry),
            metrics,
        }
    }

    /// Records one drawn frame and how long drawing it took
    pub fn record_render(&self, render_duration: Duration) {
        self.metrics.frames.inc();
        self.metrics
            .render_seconds
            .observe(render_duration.as_secs_f64());
    }

    /// Records how long converting a frame and writing it to the screen took
    pub fn record_frame_write(&self, write_duration: Duration) {
        self.metrics
            .frame_write_seconds
            .observe(write_duration.as_secs_f64());
    }

    /// Records the two parts of a frame write, the time to convert and the time to write to the device
    pub fn record_frame_write_parts(
        &self,
        convert_duration: Duration,
        device_write_duration: Duration,
    ) {
        self.metrics
            .frame_convert_seconds
            .observe(convert_duration.as_secs_f64());
        self.metrics
            .device_write_seconds
            .observe(device_write_duration.as_secs_f64());
    }

    /// Records the size of the display
    pub fn set_display_size(&self, width: u32, height: u32) {
        self.metrics.display_width.set(i64::from(width));
        self.metrics.display_height.set(i64::from(height));
    }

    /// Records which config this panel runs, by the fingerprint of its file
    pub fn set_config_loaded(&self, fingerprint: &str) {
        let labels = vec![(String::from("fingerprint"), fingerprint.to_string())];

        self.metrics.config_loaded.get_or_create(&labels).set(1);
    }

    /// Records whether the config file changed to something that could not be loaded
    pub fn set_config_reload_failed(&self, failed: bool) {
        self.metrics.config_reload_failed.set(i64::from(failed));
    }

    /// Records one request to a data source
    ///
    /// `source` is the name of the tile that asked, never its url or query
    pub fn record_fetch(&self, source: &str, kind: FetchKind, duration: Duration, succeeded: bool) {
        let labels = vec![
            (String::from("source"), source.to_string()),
            (String::from("kind"), String::from(kind.as_text())),
        ];

        self.metrics
            .fetch_seconds
            .get_or_create(&labels)
            .observe(duration.as_secs_f64());

        if succeeded {
            self.metrics
                .last_success_seconds
                .get_or_create(&labels)
                .set(unix_seconds());
        } else {
            self.metrics.fetch_errors.get_or_create(&labels).inc();
        }
    }

    /// All the metrics as text, the way Prometheus reads them
    pub fn encode(&self) -> String {
        let mut text = String::new();

        // writing into a String cannot fail, so an error here leaves the text as far as it got
        let _ = encode(&mut text, &self.registry);
        text
    }

    /// Starts answering `GET /metrics` on `listen` from a background thread
    pub fn serve(&self, listen: &str) -> Result<(), String> {
        let server = Server::http(listen)
            .map_err(|error| format!("metrics could not listen on {listen}: {error}"))?;

        let metrics = self.clone();
        thread::spawn(move || {
            for request in server.incoming_requests() {
                let is_metrics_request =
                    request.method() == &Method::Get && request.url() == METRICS_PATH;

                if !is_metrics_request {
                    let _ =
                        request.respond(Response::from_string("not found").with_status_code(404));
                    continue;
                }

                let mut response = Response::from_string(metrics.encode());
                if let Ok(header) =
                    Header::from_bytes(&b"Content-Type"[..], METRICS_CONTENT_TYPE.as_bytes())
                {
                    response.add_header(header);
                }
                let _ = request.respond(response);
            }
        });

        Ok(())
    }
}

fn new_fetch_histogram() -> Histogram {
    // 10 ms up to about 10 s
    Histogram::new(exponential_buckets(0.01, 2.0, 11))
}

fn unix_seconds() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|since_epoch| since_epoch.as_secs() as i64)
        .unwrap_or(0)
}
