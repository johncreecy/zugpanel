use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime};

use postgres::config::SslMode;
use postgres::types::{ToSql, Type};
use postgres::{Client, Config, NoTls, Row, Transaction};
use rustls::{ClientConfig, RootCertStore};
use rustls_pki_types::CertificateDer;
use rustls_pki_types::pem::PemObject;
use tokio_postgres_rustls::MakeRustlsConnect;
use zugpanel_data::{CurrentValueSource, HistoryPoint, HistoryRequest, Reading};

// the longest the panel waits to connect, and for the network to answer once connected
const CONNECT_TIMEOUT: Duration = Duration::from_secs(5);
const NETWORK_TIMEOUT: Duration = Duration::from_secs(10);

// the longest a query may run, so a slow query cannot pile up behind the next poll
const QUERY_TIMEOUT_MILLISECONDS: u32 = 5000;

/// Reads numbers from PostgreSQL by running queries
///
/// `query` must return one row with one number, that is the current value
/// `history_query` must return rows of a time and a number, that is the past values
///
/// Every query runs in a read only transaction, so a query that tries to change data fails
///
/// The connection is encrypted with TLS unless the url says `sslmode=disable`
/// The certificate of the server and its host name are always checked, against the certificate
/// authorities every browser knows, or against the one in the `ca_cert` file for a private one
pub struct PostgresSource {
    config: Config,
    // checks the certificate of the server, against the public authorities or the one from `with_ca_cert`
    tls: MakeRustlsConnect,
    query: String,
    history_query: Option<String>,
    label: String,
    unit: Option<String>,
    // opened when it is first needed, and again after the connection was lost
    client: Mutex<Option<Client>>,
}

impl PostgresSource {
    /// Checks the address, but does not connect yet
    ///
    /// `url` looks like postgres://user@host:5432/database
    /// It is encrypted unless the url ends with ?sslmode=disable, ?sslmode=prefer encrypts when the
    /// server can and falls back to no encryption when it cannot, which an attacker can force
    /// `password` is used instead of one in the url, it is better kept out of the url
    pub fn new(
        url: &str,
        password: Option<&str>,
        query: &str,
        history_query: Option<&str>,
        label: &str,
        unit: Option<&str>,
    ) -> Result<Self, String> {
        let mut config: Config = url
            .parse()
            .map_err(|error| format!("invalid postgres url: {error}"))?;

        if config.get_user().is_none() {
            return Err(String::from(
                "the postgres url needs a user, like postgres://user@host/database",
            ));
        }
        if config.get_hosts().is_empty() {
            return Err(String::from(
                "the postgres url needs a host, like postgres://user@host/database",
            ));
        }

        if let Some(password) = password {
            config.password(password);
        }

        // a url that says nothing about it gets the safe choice, the library would pick prefer
        if !url.contains("sslmode=") {
            config.ssl_mode(SslMode::Require);
        }

        config.connect_timeout(CONNECT_TIMEOUT);
        config.tcp_user_timeout(NETWORK_TIMEOUT);
        // a query cannot run for long, and nothing is written unless a query is allowed to switch that off
        // the read only transaction each query runs in is what holds, a query cannot switch it off
        config.options(&format!(
            "-c default_transaction_read_only=on -c statement_timeout={QUERY_TIMEOUT_MILLISECONDS}"
        ));

        Ok(Self {
            config,
            tls: tls_connector(None)?,
            query: query.to_string(),
            history_query: history_query.map(String::from),
            label: label.to_string(),
            unit: unit.map(String::from),
            client: Mutex::new(None),
        })
    }

    /// Trusts only the certificate authority in this file for the server, in place of the public ones
    /// The file is in pem format, it is read now, so a file that is missing is an error of the config
    pub fn with_ca_cert(mut self, path: &str) -> Result<Self, String> {
        self.tls = tls_connector(Some(path))?;
        Ok(self)
    }

    // Opens a connection, with TLS unless the url turned it off
    fn connect(&self) -> Result<Client, String> {
        let ssl_mode = self.config.get_ssl_mode();

        let result = if ssl_mode == SslMode::Disable {
            self.config.connect(NoTls)
        } else {
            self.config.connect(self.tls.clone())
        };

        result.map_err(|error| describe_connect_error(&error, ssl_mode))
    }

    // Runs `work` in a read only transaction, connecting first if there is no connection
    // A lost connection is dropped, so the next call connects again
    fn in_read_only_transaction<T>(
        &self,
        work: impl FnOnce(&mut Transaction<'_>) -> Result<T, String>,
    ) -> Result<T, String> {
        let mut slot = self
            .client
            .lock()
            .map_err(|_| String::from("the postgres connection is unusable"))?;

        let connection_is_usable = slot.as_ref().is_some_and(|client| !client.is_closed());
        if !connection_is_usable {
            *slot = Some(self.connect()?);
        }

        let Some(client) = slot.as_mut() else {
            return Err(String::from("the postgres connection is unusable"));
        };

        let result = run_read_only(client, work);

        if client.is_closed() {
            *slot = None;
        }

        result
    }
}

// Nothing is kept from the transaction, it ends by being rolled back
fn run_read_only<T>(
    client: &mut Client,
    work: impl FnOnce(&mut Transaction<'_>) -> Result<T, String>,
) -> Result<T, String> {
    let mut transaction = client
        .build_transaction()
        .read_only(true)
        .start()
        .map_err(|error| describe_error("postgres query failed", &error))?;

    let result = work(&mut transaction);

    // an error here is not worth reporting, the answer is already known and a lost connection is dropped
    let _ = transaction.rollback();

    result
}

impl CurrentValueSource for PostgresSource {
    fn current_value(&self) -> Result<Reading, String> {
        let value = self.in_read_only_transaction(|transaction| {
            // two rows are enough to know there are too many, the rest are not read
            let mut rows = transaction
                .query_raw(self.query.as_str(), std::iter::empty::<&dyn ToSql>())
                .map_err(|error| describe_error("postgres query failed", &error))?;

            let first = fallible_next(&mut rows)?;
            // asking again after the last row is an error, so only ask when there was a first
            let has_more_rows = match first {
                Some(_) => fallible_next(&mut rows)?.is_some(),
                None => false,
            };

            single_number(first, has_more_rows)
        })?;

        Ok(Reading {
            label: self.label.clone(),
            value,
            unit: self.unit.clone(),
            climate: None,
        })
    }

    fn history(&self, request: HistoryRequest) -> Result<Vec<HistoryPoint>, String> {
        let Some(history_query) = &self.history_query else {
            return Err(String::from(
                "this tile has no history_query, so its history cannot be loaded",
            ));
        };

        self.in_read_only_transaction(|transaction| {
            let statement = transaction
                .prepare(history_query)
                .map_err(|error| describe_error("postgres history query failed", &error))?;

            check_history_columns(statement.columns().iter().map(|column| column.type_()))?;

            let now = SystemTime::now();
            let start = now
                .checked_sub(request.range)
                .unwrap_or(SystemTime::UNIX_EPOCH);
            let step_seconds = request.step.as_secs_f64();

            // the query can use the start time as $1 and the step in seconds as $2
            let parameters = history_parameters(statement.params(), &start, &step_seconds)?;

            let rows = transaction
                .query(&statement, &parameters)
                .map_err(|error| describe_error("postgres history query failed", &error))?;

            history_from_rows(&rows, now)
        })
    }
}

// The next row, a failure to read one is an error
fn fallible_next(rows: &mut postgres::RowIter<'_>) -> Result<Option<Row>, String> {
    use postgres::fallible_iterator::FallibleIterator;

    rows.next()
        .map_err(|error| describe_error("postgres query failed", &error))
}

// The one number a live query must return
fn single_number(first_row: Option<Row>, has_more_rows: bool) -> Result<f64, String> {
    let Some(row) = first_row else {
        return Err(String::from("query returned no data"));
    };
    if has_more_rows {
        return Err(String::from(
            "query returned more than one row, it must return only one, try ORDER BY and LIMIT 1",
        ));
    }
    if row.len() != 1 {
        return Err(format!(
            "query returned {} columns, it must return only one",
            row.len()
        ));
    }

    number_in_column(&row, 0)?.ok_or_else(|| String::from("query returned null, not a number"))
}

// The number in a column, None for null
// Postgres has many number types, the ones that fit in a float are accepted
fn number_in_column(row: &Row, column: usize) -> Result<Option<f64>, String> {
    let column_type = row.columns()[column].type_();

    let value = if *column_type == Type::FLOAT8 {
        row.try_get::<_, Option<f64>>(column)
    } else if *column_type == Type::FLOAT4 {
        row.try_get::<_, Option<f32>>(column)
            .map(|value| value.map(f64::from))
    } else if *column_type == Type::INT8 {
        row.try_get::<_, Option<i64>>(column)
            .map(|value| value.map(|number| number as f64))
    } else if *column_type == Type::INT4 {
        row.try_get::<_, Option<i32>>(column)
            .map(|value| value.map(f64::from))
    } else if *column_type == Type::INT2 {
        row.try_get::<_, Option<i16>>(column)
            .map(|value| value.map(f64::from))
    } else {
        return Err(not_a_supported_number(column_type));
    };

    let value = value.map_err(|error| format!("could not read the number: {error}"))?;

    match value {
        Some(number) if !number.is_finite() => {
            Err(String::from("query returned a number that is not finite"))
        }
        other => Ok(other),
    }
}

fn not_a_supported_number(column_type: &Type) -> String {
    format!("query returned a {column_type}, cast it to a number, like value::float8")
}

// The history query must give a time and a number
fn check_history_columns<'a>(
    mut column_types: impl Iterator<Item = &'a Type>,
) -> Result<(), String> {
    let time_type = column_types.next();
    let number_type = column_types.next();
    let has_more = column_types.next().is_some();

    let (Some(time_type), Some(number_type), false) = (time_type, number_type, has_more) else {
        return Err(String::from(
            "history_query must return two columns, a time and a number",
        ));
    };

    if *time_type != Type::TIMESTAMPTZ && *time_type != Type::TIMESTAMP {
        return Err(format!(
            "history_query must return a time as its first column, it returned a {time_type}"
        ));
    }

    let number_types = [
        Type::FLOAT8,
        Type::FLOAT4,
        Type::INT8,
        Type::INT4,
        Type::INT2,
    ];
    if !number_types.contains(number_type) {
        return Err(not_a_supported_number(number_type));
    }

    Ok(())
}

// What to pass for the parameters the history query has, $1 is the start time and $2 the step in seconds
fn history_parameters<'a>(
    parameter_types: &[Type],
    start: &'a SystemTime,
    step_seconds: &'a f64,
) -> Result<Vec<&'a (dyn ToSql + Sync)>, String> {
    let mut parameters: Vec<&(dyn ToSql + Sync)> = Vec::new();

    for (position, parameter_type) in parameter_types.iter().enumerate() {
        let number = position + 1;

        match number {
            1 => {
                if *parameter_type != Type::TIMESTAMPTZ && *parameter_type != Type::TIMESTAMP {
                    return Err(format!(
                        "$1 in history_query is the start time, but it is used as a {parameter_type}, write $1::timestamptz"
                    ));
                }
                parameters.push(start);
            }
            2 => {
                if *parameter_type != Type::FLOAT8 {
                    return Err(format!(
                        "$2 in history_query is the step in seconds, but it is used as a {parameter_type}, write $2::float8"
                    ));
                }
                parameters.push(step_seconds);
            }
            _ => {
                return Err(String::from(
                    "history_query can only use $1, the start time, and $2, the step in seconds",
                ));
            }
        }
    }

    Ok(parameters)
}

// The points of the rows, oldest first, rows without a time or a number are skipped
fn history_from_rows(rows: &[Row], now: SystemTime) -> Result<Vec<HistoryPoint>, String> {
    let mut points = Vec::new();

    for row in rows {
        let recorded_at = row
            .try_get::<_, Option<SystemTime>>(0)
            .map_err(|error| format!("could not read a time: {error}"))?;
        let value = number_in_column(row, 1)?;

        if let (Some(recorded_at), Some(value)) = (recorded_at, value) {
            points.push(history_point(recorded_at, now, value));
        }
    }

    // oldest first, whatever order the query gave
    points.sort_by_key(|point| std::cmp::Reverse(point.age));

    Ok(points)
}

// How long before `now` a value was recorded, a time in the future counts as now
fn history_point(recorded_at: SystemTime, now: SystemTime, value: f64) -> HistoryPoint {
    let age = now.duration_since(recorded_at).unwrap_or(Duration::ZERO);

    HistoryPoint { age, value }
}

// The certificates the server may be trusted with: the one file, or the public authorities
// The certificate of the server and its host name are checked against them
fn tls_connector(ca_cert: Option<&str>) -> Result<MakeRustlsConnect, String> {
    let mut trusted = RootCertStore::empty();

    match ca_cert {
        Some(path) => {
            let certificates = CertificateDer::pem_file_iter(path)
                .map_err(|error| format!("could not read ca_cert {path}: {error}"))?;

            let mut added = 0;
            for certificate in certificates {
                let certificate = certificate.map_err(|error| {
                    format!("ca_cert {path} is not a certificate file in pem format: {error}")
                })?;
                trusted.add(certificate).map_err(|error| {
                    format!("ca_cert {path} has a certificate that cannot be used: {error}")
                })?;
                added += 1;
            }

            if added == 0 {
                return Err(format!("ca_cert {path} has no certificate in it"));
            }
        }
        None => trusted.extend(webpki_roots::TLS_SERVER_ROOTS.iter().cloned()),
    }

    // the same crypto library the http sources use, so the build has one
    let provider = Arc::new(rustls::crypto::aws_lc_rs::default_provider());
    let config = ClientConfig::builder_with_provider(provider)
        .with_safe_default_protocol_versions()
        .map_err(|error| format!("could not set up TLS: {error}"))?
        .with_root_certificates(trusted)
        .with_no_client_auth();

    Ok(MakeRustlsConnect::new(config))
}

// Like `describe_error` for a connection that could not be made, with what to do about a TLS problem
fn describe_connect_error(error: &postgres::Error, ssl_mode: SslMode) -> String {
    let message = describe_error("could not connect to postgres", error);

    match tls_hint(&message, ssl_mode) {
        Some(hint) => format!("{message} ({hint})"),
        None => message,
    }
}

// What to try when the connection failed for a reason of TLS
fn tls_hint(message: &str, ssl_mode: SslMode) -> Option<&'static str> {
    if message.contains("server does not support TLS") {
        return Some(
            "this server has no TLS, add ?sslmode=disable to the url to connect without encryption",
        );
    }

    // the certificate is fine, but it is for another name than the one in the url
    if message.contains("not valid for name") || message.contains("NotValidForName") {
        return Some(
            "the host name in the url must be one the certificate of the server is made for",
        );
    }

    let certificate_problem =
        message.contains("invalid peer certificate") || message.contains("UnknownIssuer");
    if certificate_problem && ssl_mode != SslMode::Disable {
        return Some(
            "the certificate of the server is checked, a private authority needs ca_cert in the source",
        );
    }

    None
}

// The message of the database when there is one, it says what is wrong with a query
fn describe_error(what: &str, error: &postgres::Error) -> String {
    match error.as_db_error() {
        Some(database_error) => format!("{what}: {}", database_error.message()),
        None => match std::error::Error::source(error) {
            Some(cause) => format!("{what}: {cause}"),
            None => format!("{what}: {error}"),
        },
    }
}

// ---------------------------------------------------------------------------
// TESTS
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;

    fn seconds_after_start(seconds: u64) -> SystemTime {
        SystemTime::UNIX_EPOCH + Duration::from_secs(seconds)
    }

    #[test]
    fn a_value_has_the_age_of_how_long_ago_it_was_recorded() {
        let point = history_point(seconds_after_start(100), seconds_after_start(160), 3.5);

        assert_eq!(point.age, Duration::from_secs(60));
        assert_eq!(point.value, 3.5);
    }

    #[test]
    fn a_value_recorded_in_the_future_has_no_age() {
        let point = history_point(seconds_after_start(200), seconds_after_start(100), 1.0);

        assert_eq!(point.age, Duration::ZERO);
    }

    #[test]
    fn history_columns_of_a_time_and_a_number_are_accepted() {
        let types = [Type::TIMESTAMPTZ, Type::FLOAT8];

        assert!(check_history_columns(types.iter()).is_ok());
    }

    #[test]
    fn a_time_without_a_zone_and_other_number_types_are_accepted() {
        for number_type in [Type::FLOAT4, Type::INT2, Type::INT4, Type::INT8] {
            let types = [Type::TIMESTAMP, number_type];

            assert!(check_history_columns(types.iter()).is_ok());
        }
    }

    #[test]
    fn history_needs_exactly_two_columns() {
        for types in [
            vec![Type::TIMESTAMPTZ],
            vec![Type::TIMESTAMPTZ, Type::FLOAT8, Type::FLOAT8],
            vec![],
        ] {
            let message = match check_history_columns(types.iter()) {
                Ok(()) => panic!("expected an error for {} columns", types.len()),
                Err(message) => message,
            };

            assert!(message.contains("two columns"), "got: {message}");
        }
    }

    #[test]
    fn history_needs_a_time_first() {
        let types = [Type::FLOAT8, Type::FLOAT8];

        let message = match check_history_columns(types.iter()) {
            Ok(()) => panic!("expected an error"),
            Err(message) => message,
        };

        assert!(message.contains("first column"), "got: {message}");
    }

    #[test]
    fn history_needs_a_number_second_and_says_how_to_cast() {
        let types = [Type::TIMESTAMPTZ, Type::NUMERIC];

        let message = match check_history_columns(types.iter()) {
            Ok(()) => panic!("expected an error"),
            Err(message) => message,
        };

        assert!(message.contains("::float8"), "got: {message}");
    }

    #[test]
    fn a_query_with_no_parameters_gets_none() {
        let start = SystemTime::UNIX_EPOCH;

        let parameters = history_parameters(&[], &start, &1.0);

        assert_eq!(parameters.map(|list| list.len()), Ok(0));
    }

    #[test]
    fn the_start_time_is_the_first_parameter_and_the_step_the_second() {
        let start = SystemTime::UNIX_EPOCH;

        let only_start = history_parameters(&[Type::TIMESTAMPTZ], &start, &1.0);
        let both = history_parameters(&[Type::TIMESTAMP, Type::FLOAT8], &start, &1.0);

        assert_eq!(only_start.map(|list| list.len()), Ok(1));
        assert_eq!(both.map(|list| list.len()), Ok(2));
    }

    #[test]
    fn a_parameter_of_the_wrong_type_says_what_to_write() {
        let start = SystemTime::UNIX_EPOCH;

        let first = history_parameters(&[Type::TEXT], &start, &1.0).map(|list| list.len());
        let second = history_parameters(&[Type::TIMESTAMPTZ, Type::INT4], &start, &1.0)
            .map(|list| list.len());

        assert_eq!(
            first.map_err(|message| message.contains("$1::timestamptz")),
            Err(true)
        );
        assert_eq!(
            second.map_err(|message| message.contains("$2::float8")),
            Err(true)
        );
    }

    #[test]
    fn a_third_parameter_is_rejected() {
        let start = SystemTime::UNIX_EPOCH;
        let types = [Type::TIMESTAMPTZ, Type::FLOAT8, Type::FLOAT8];

        let result = history_parameters(&types, &start, &1.0).map(|list| list.len());

        assert_eq!(result.map_err(|message| message.contains("$1")), Err(true));
    }

    #[test]
    fn a_url_with_no_user_is_rejected() {
        let result =
            PostgresSource::new("postgres://localhost/db", None, "select 1", None, "x", None);

        match result {
            Ok(_) => panic!("expected an error"),
            Err(message) => assert!(message.contains("needs a user"), "got: {message}"),
        }
    }

    fn ssl_mode_of(url: &str) -> SslMode {
        match PostgresSource::new(url, None, "select 1", None, "x", None) {
            Ok(source) => source.config.get_ssl_mode(),
            Err(message) => panic!("{message}"),
        }
    }

    #[test]
    fn a_url_that_says_nothing_about_encryption_requires_it() {
        assert_eq!(ssl_mode_of("postgres://user@host/db"), SslMode::Require);
    }

    #[test]
    fn a_url_can_turn_encryption_off() {
        assert_eq!(
            ssl_mode_of("postgres://user@host/db?sslmode=disable"),
            SslMode::Disable
        );
    }

    #[test]
    fn a_url_can_ask_for_encryption_when_the_server_can() {
        assert_eq!(
            ssl_mode_of("postgres://user@host/db?sslmode=prefer"),
            SslMode::Prefer
        );
    }

    #[test]
    fn the_public_authorities_are_trusted_when_there_is_no_ca_cert() {
        assert!(tls_connector(None).is_ok());
    }

    #[test]
    fn a_ca_cert_that_is_missing_names_its_path() {
        match tls_connector(Some("/no/such/folder/ca.pem")) {
            Ok(_) => panic!("expected an error"),
            Err(message) => {
                assert!(message.contains("/no/such/folder/ca.pem"), "got: {message}");
                assert!(message.contains("could not read ca_cert"), "got: {message}");
            }
        }
    }

    #[test]
    fn a_ca_cert_with_no_certificate_in_it_is_rejected() {
        let path =
            std::env::temp_dir().join(format!("zugpanel-empty-ca-{}.pem", std::process::id()));
        if let Err(error) = std::fs::write(&path, "this is not a certificate\n") {
            panic!("could not write the test file: {error}");
        }

        let result = tls_connector(path.to_str());
        let _ = std::fs::remove_file(&path);

        match result {
            Ok(_) => panic!("expected an error"),
            Err(message) => assert!(
                message.contains("has no certificate in it"),
                "got: {message}"
            ),
        }
    }

    #[test]
    fn a_server_without_tls_says_how_to_connect_without_it() {
        let hint = tls_hint(
            "could not connect to postgres: server does not support TLS",
            SslMode::Require,
        );

        assert!(hint.is_some_and(|text| text.contains("sslmode=disable")));
    }

    #[test]
    fn a_certificate_nobody_trusts_says_to_use_ca_cert() {
        let hint = tls_hint(
            "could not connect to postgres: invalid peer certificate: UnknownIssuer",
            SslMode::Require,
        );

        assert!(hint.is_some_and(|text| text.contains("ca_cert")));
    }

    #[test]
    fn a_certificate_for_another_name_says_which_name_to_use() {
        let hint = tls_hint(
            "could not connect to postgres: invalid peer certificate: certificate not valid for name \"db.example\"",
            SslMode::Require,
        );

        assert!(hint.is_some_and(|text| text.contains("host name")));
    }

    #[test]
    fn an_error_that_is_not_about_tls_gets_no_hint() {
        assert_eq!(
            tls_hint(
                "could not connect to postgres: password authentication failed",
                SslMode::Require
            ),
            None
        );
    }

    #[test]
    fn a_url_that_is_not_a_postgres_url_is_rejected() {
        let result = PostgresSource::new("http://example.com", None, "select 1", None, "x", None);

        match result {
            Ok(_) => panic!("expected an error"),
            Err(message) => assert!(message.contains("invalid postgres url"), "got: {message}"),
        }
    }
}
