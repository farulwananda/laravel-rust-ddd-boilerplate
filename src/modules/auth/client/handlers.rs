use laravel::auth::Passwords;
use laravel::config::Section;
use laravel::mail;
use laravel::prelude::*;
use laravel::validation::{InvalidInput, invalid};

use super::forms::{ForgotPasswordForm, GoogleLoginForm, LoginForm, RegisterForm, ResetPasswordForm};
use super::resources::{TokenPairResource, UserResource};
use crate::modules::auth::application::{self, AuthSettings, InvalidCredentials, ResetPasswordMail};
use crate::modules::auth::domain::{self, Ability, User};
use crate::modules::auth::google::GoogleError;
use crate::shared::api;

pub async fn register(Valid(form): Valid<RegisterForm>) -> laravel::Result<Response> {
    let pair = application::register(&form.name, &form.email, &form.password, &form.device_name).await?;

    Ok(api::created("Pendaftaran berhasil.", TokenPairResource::from(pair)))
}

pub async fn login(Valid(form): Valid<LoginForm>) -> laravel::Result<Response> {
    let pair = match application::login(&form.email, &form.password, &form.device_name).await {
        Err(error) if error.is::<InvalidCredentials>() => invalid!("email" => "Email atau kata sandi salah."),
        result => result?,
    };

    Ok(api::respond(
        StatusCode::OK,
        "Berhasil masuk.",
        TokenPairResource::from(pair),
    ))
}

pub async fn login_with_google(Valid(form): Valid<GoogleLoginForm>) -> laravel::Result<Response> {
    let pair = match application::login_with_google(&form.access_token, &form.device_name).await {
        Err(error) => match error.downcast_ref::<GoogleError>() {
            Some(GoogleError::InvalidToken) => invalid!(
                "access_token" => "Login Google gagal atau sudah kedaluwarsa. Coba masuk dengan Google lagi."
            ),
            Some(GoogleError::EmailMissing) => invalid!(
                "access_token" => "Akun Google ini tidak punya alamat email. Gunakan akun Google lain."
            ),
            None => return Err(error),
        },
        Ok(pair) => pair,
    };

    Ok(api::respond(
        StatusCode::OK,
        "Berhasil masuk.",
        TokenPairResource::from(pair),
    ))
}

pub async fn me(Authenticated(user): Authenticated<User>) -> Response {
    api::ok(UserResource::from(&user))
}

pub async fn refresh(Authenticated(user): Authenticated<User>, request: Request) -> laravel::Result<Response> {
    let token = request.bearer_token().unwrap_or_default();
    let token = domain::find_token(token, Ability::Refresh).await?.or_abort(401)?;
    let pair = application::refresh_token_pair(user, token).await?;

    Ok(api::ok(TokenPairResource::from(pair)))
}

pub async fn logout(request: Request) -> laravel::Result<Response> {
    application::logout(request.bearer_token().unwrap_or_default()).await?;

    Ok(api::message("Berhasil keluar."))
}

/// Always answers the same way, so the endpoint does not reveal which emails are registered. A second request
/// within a minute sends nothing.
pub async fn forgot_password(
    passwords: Passwords<User>,
    settings: Section<AuthSettings>,
    Valid(form): Valid<ForgotPasswordForm>,
) -> laravel::Result<Response> {
    let frontend_url = settings.frontend_url.trim_end_matches('/').to_owned();

    passwords
        .send_reset_link_with(&form.email, async move |user, token| {
            let query = serde_urlencoded::to_string([("token", token.as_str()), ("email", user.email.as_str())])
                .map_err(|error| laravel::Error::msg(error.to_string()))?;
            let url = format!("{frontend_url}/reset-password?{query}");

            mail::to(&user)
                .queue(ResetPasswordMail {
                    name: user.name.clone(),
                    url,
                })
                .await?;

            Ok(())
        })
        .await?;

    Ok(api::message(
        "Jika email terdaftar, link untuk mengatur ulang kata sandi sudah dikirim.",
    ))
}

pub async fn reset_password(
    passwords: Passwords<User>,
    Valid(form): Valid<ResetPasswordForm>,
) -> laravel::Result<Response> {
    match application::reset_password(&passwords, &form.email, &form.token, &form.password).await {
        Err(error) if error.is::<InvalidInput>() => invalid!(
            "email" => "Link atur ulang kata sandi tidak valid atau sudah kedaluwarsa. Minta link baru."
        ),
        result => result?,
    }

    Ok(api::message(
        "Kata sandi berhasil diubah. Silakan masuk dengan kata sandi baru.",
    ))
}
