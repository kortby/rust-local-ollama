use app::models::User;
use laravel::auth::ResetPasswordEmail;
use laravel::mail;
use laravel::testing::prelude::*;

#[laravel::test]
async fn the_reset_password_link_screen_can_be_rendered(app: Application) {
    app.get("/forgot-password")
        .await
        .assert_ok()
        .assert_inertia()
        .component("auth/ForgotPassword");
}

#[laravel::test]
async fn a_reset_password_link_can_be_requested(app: Application) -> laravel::Result<()> {
    let mail = mail::fake();
    let user = User::factory().create().await?;

    app.post("/forgot-password")
        .form([("email", user.email.as_str())])
        .await
        .assert_redirect();

    assert_eq!(mail.queued::<ResetPasswordEmail>().len(), 1);

    Ok(())
}

#[laravel::test]
async fn the_password_can_be_reset_with_a_valid_token(app: Application) -> laravel::Result<()> {
    let mail = mail::fake();
    let user = User::factory().create().await?;

    app.post("/forgot-password")
        .form([("email", user.email.as_str())])
        .await
        .assert_redirect();

    let emails = mail.queued::<ResetPasswordEmail>();
    let token = &emails[0].mailable().token;

    app.get(format!("/reset-password/{token}?email={}", user.email))
        .await
        .assert_ok()
        .assert_inertia()
        .component("auth/ResetPassword")
        .equals("email", user.email.as_str())
        .equals("token", token.as_str());

    app.post("/reset-password")
        .form([
            ("token", token.as_str()),
            ("email", user.email.as_str()),
            ("password", "new-password"),
            ("password_confirmation", "new-password"),
        ])
        .await
        .assert_redirect_to("/login");

    app.post("/login")
        .form([("email", user.email.as_str()), ("password", "new-password")])
        .await
        .assert_authenticated_as(&user);

    Ok(())
}

#[laravel::test]
async fn the_password_cannot_be_reset_with_an_invalid_token(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;

    app.post("/reset-password")
        .form([
            ("token", "invalid-token"),
            ("email", user.email.as_str()),
            ("password", "new-password"),
            ("password_confirmation", "new-password"),
        ])
        .await
        .assert_invalid(&["email"]);

    Ok(())
}
