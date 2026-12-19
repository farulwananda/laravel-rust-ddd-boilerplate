use laravel::config::Section;
use laravel::time::ExactDuration;

#[derive(Debug, Clone, Section)]
pub struct ApiSettings {
    /// The key the app's own clients send in `X-Api-Key`. Empty refuses every client and backoffice request.
    #[env("API_KEY", default = "")]
    pub api_key: String,
    #[env("CORS_ALLOWED_ORIGINS", separator = ",")]
    pub allowed_origins: Vec<String>,
    /// The hosts this API answers on, `*.example.com` covering subdomains. Empty allows any host: set it in
    /// production.
    #[env("APP_TRUSTED_HOSTS", separator = ",")]
    pub trusted_hosts: Vec<String>,
    #[env("SECURITY_HEADERS_HSTS", default = true)]
    pub hsts: bool,
    /// The cache store for replayed responses and their locks; empty uses the default store.
    #[env("IDEMPOTENCY_STORE")]
    pub idempotency_store: Option<String>,
    #[env("IDEMPOTENCY_LIFETIME_SECONDS", seconds, default = 86400)]
    pub idempotency_lifetime: ExactDuration,
    #[env("IDEMPOTENCY_LOCK_SECONDS", seconds, default = 30)]
    pub idempotency_lock: ExactDuration,
}
