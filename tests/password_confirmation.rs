use app::models::User;
use laravel::testing::prelude::*;

#[laravel::test]
async fn the_confirm_password_screen_can_be_rendered(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;

    app.get("/confirm-password")
        .acting_as(&user)
        .await
        .assert_ok()
        .assert_inertia()
        .component("auth/ConfirmPassword");

    Ok(())
}

#[laravel::test]
async fn the_password_can_be_confirmed(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;

    app.post("/confirm-password")
        .acting_as(&user)
        .form([("password", "password")])
        .await
        .assert_redirect_to("/dashboard")
        .assert_session_present(laravel_breeze::CONFIRMED_AT);

    Ok(())
}

#[laravel::test]
async fn the_password_is_not_confirmed_with_an_invalid_password(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;

    app.post("/confirm-password")
        .acting_as(&user)
        .form([("password", "wrong-password")])
        .await
        .assert_invalid(&["password"]);

    Ok(())
}
