use laravel::config::Section;

/// Configures the Auth module.
#[derive(Debug, Clone, Section)]
pub struct AuthSettings {
    /// How long an access token works, in minutes.
    #[env("AUTH_ACCESS_TOKEN_MINUTES", default = 15)]
    pub access_token_minutes: i64,
    /// How long a refresh token works, in minutes.
    #[env("AUTH_REFRESH_TOKEN_MINUTES", default = 43200)]
    pub refresh_token_minutes: i64,
    /// The web app's base URL; password reset links point to its reset page.
    #[env("FRONTEND_URL", default = "http://localhost:3000")]
    pub frontend_url: String,
}
