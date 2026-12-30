use thiserror::Error;

/// Canonical error type shared by all Rust CLI domains.
#[derive(Debug, Error)]
pub enum GrafanaCliError {
    #[error("Dashboard diff found {0} differing item(s).")]
    DashboardDifferences(usize),
    #[error("Found {differences} alerting differences across {checked} files.")]
    AlertDifferences { differences: usize, checked: usize },
    #[error(
        "Found {differences} datasource difference(s) across {checked} exported datasource(s)."
    )]
    DatasourceDifferences { differences: usize, checked: usize },
    #[error("{0}")]
    Message(String),
    #[error("{0}")]
    Validation(String),
    #[error("{0}")]
    Tui(String),
    #[error("{0}")]
    Editor(String),
    #[error("Invalid URL for {context}: {details}")]
    Url { context: String, details: String },
    #[error("Invalid header name: {name}")]
    HeaderName { name: String },
    #[error("Invalid header value for {name}: {details}")]
    HeaderValue { name: String, details: String },
    #[error("Failed to parse {target}: {details}")]
    Parse { target: String, details: String },
    #[error("HTTP error {status_code} for {}: {}", diagnostic_url(.url), diagnostic_body(.body))]
    ApiResponse {
        status_code: u16,
        url: String,
        body: String,
    },
    #[error("{context}: {source}")]
    Context {
        context: String,
        #[source]
        source: Box<GrafanaCliError>,
    },
    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),
    #[error("JSON error: {0}")]
    Json(#[from] serde_json::Error),
    #[error("HTTP client error: {0}")]
    Http(#[source] reqwest::Error),
}

impl From<reqwest::Error> for GrafanaCliError {
    fn from(mut error: reqwest::Error) -> Self {
        if let Some(url) = error.url_mut() {
            sanitize_url(url);
        }
        Self::Http(error)
    }
}

fn sanitize_url(url: &mut reqwest::Url) {
    let _ = url.set_username("");
    let _ = url.set_password(None);
    url.set_query(None);
    url.set_fragment(None);
}

fn diagnostic_url(raw: &str) -> String {
    let Ok(mut url) = reqwest::Url::parse(raw) else {
        if raw.contains('@') {
            return "invalid URL".to_string();
        }
        return raw.split(['?', '#']).next().unwrap_or_default().to_owned();
    };
    sanitize_url(&mut url);
    url.to_string()
}

fn diagnostic_body(body: &str) -> String {
    // Preserve the typed error for callers, without printing echoed payloads.
    let parsed = serde_json::from_str::<serde_json::Value>(body);
    let detail = match &parsed {
        Ok(value) => value
            .get("message")
            .and_then(|v| v.as_str())
            .unwrap_or("No error message"),
        Err(_) => body,
    };
    let lower = detail
        .to_ascii_lowercase()
        .replace(char::is_whitespace, " ");
    if [
        "password",
        "token",
        "authorization",
        "secret",
        "bearer ",
        "basic ",
        "glsa_",
        "apikey",
        "api_key",
        "://",
        "{",
        "<",
    ]
    .iter()
    .any(|key| lower.contains(key))
    {
        return "Response details redacted".to_string();
    }
    detail
        .chars()
        .filter(|c| !c.is_control())
        .take(500)
        .collect()
}

/// Repository-wide result alias using [`GrafanaCliError`].
pub type Result<T> = std::result::Result<T, GrafanaCliError>;

/// Build a plain user-facing CLI error message.
pub fn message(text: impl Into<String>) -> GrafanaCliError {
    GrafanaCliError::Message(text.into())
}

/// Build a structured local validation failure.
pub fn validation(text: impl Into<String>) -> GrafanaCliError {
    GrafanaCliError::Validation(text.into())
}

/// Build a structured terminal/TUI failure.
pub fn tui(text: impl Into<String>) -> GrafanaCliError {
    GrafanaCliError::Tui(text.into())
}

/// Build a canonical feature-disabled error for interactive TUI surfaces.
pub fn tui_feature_required(surface: &str) -> GrafanaCliError {
    tui(format!("{surface} requires the `tui` feature."))
}

/// Build a structured external-editor failure.
pub fn editor(text: impl Into<String>) -> GrafanaCliError {
    GrafanaCliError::Editor(text.into())
}

/// Build a structured HTTP/API error with status code and response body context.
pub fn api_response(
    status_code: u16,
    url: impl Into<String>,
    body: impl Into<String>,
) -> GrafanaCliError {
    GrafanaCliError::ApiResponse {
        status_code,
        url: url.into(),
        body: body.into(),
    }
}

/// Build a structured URL parsing/validation failure.
pub fn invalid_url(context: impl Into<String>, source: impl std::fmt::Display) -> GrafanaCliError {
    GrafanaCliError::Url {
        context: context.into(),
        details: source.to_string(),
    }
}

/// Build a structured invalid-header-name failure.
pub fn invalid_header_name(name: impl Into<String>) -> GrafanaCliError {
    GrafanaCliError::HeaderName { name: name.into() }
}

/// Build a structured invalid-header-value failure.
pub fn invalid_header_value(
    name: impl Into<String>,
    source: impl std::fmt::Display,
) -> GrafanaCliError {
    GrafanaCliError::HeaderValue {
        name: name.into(),
        details: source.to_string(),
    }
}

/// Build a structured parsing failure for local text/value decoding.
pub fn parse_error(target: impl Into<String>, details: impl Into<String>) -> GrafanaCliError {
    GrafanaCliError::Parse {
        target: target.into(),
        details: details.into(),
    }
}

impl GrafanaCliError {
    /// Attach higher-level context while preserving the original typed error.
    pub fn with_context(self, context: impl Into<String>) -> Self {
        GrafanaCliError::Context {
            context: context.into(),
            source: Box::new(self),
        }
    }

    /// Return the HTTP status code for API errors and `None` for local failures.
    pub fn status_code(&self) -> Option<u16> {
        match self {
            GrafanaCliError::ApiResponse { status_code, .. } => Some(*status_code),
            GrafanaCliError::Context { source, .. } => source.status_code(),
            _ => None,
        }
    }

    /// Return a stable category label for shared error handling/reporting.
    pub fn kind(&self) -> &'static str {
        match self {
            GrafanaCliError::DashboardDifferences(_) => "dashboard-differences",
            GrafanaCliError::AlertDifferences { .. } => "alert-differences",
            GrafanaCliError::DatasourceDifferences { .. } => "datasource-differences",
            GrafanaCliError::Message(_) => "message",
            GrafanaCliError::Validation(_) => "validation",
            GrafanaCliError::Tui(_) => "tui",
            GrafanaCliError::Editor(_) => "editor",
            GrafanaCliError::Url { .. } => "url",
            GrafanaCliError::HeaderName { .. } => "header-name",
            GrafanaCliError::HeaderValue { .. } => "header-value",
            GrafanaCliError::Parse { .. } => "parse",
            GrafanaCliError::Context { .. } => "context",
            GrafanaCliError::ApiResponse { .. } => "api-response",
            GrafanaCliError::Io(_) => "io",
            GrafanaCliError::Json(_) => "json",
            GrafanaCliError::Http(_) => "http",
        }
    }
}
