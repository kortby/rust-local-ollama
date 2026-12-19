use app::models::User;
use laravel::testing::prelude::*;

#[laravel::test]
async fn the_password_can_be_updated(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;

    app.put("/password")
        .acting_as(&user)
        .from("/profile")
        .form([
            ("current_password", "password"),
            ("password", "new-password"),
            ("password_confirmation", "new-password"),
        ])
        .await
        .assert_valid(&[])
        .assert_redirect_to("/profile");

    app.post("/login")
        .form([("email", user.email.as_str()), ("password", "new-password")])
        .await
        .assert_authenticated_as(&user);

    Ok(())
}

#[laravel::test]
async fn the_correct_password_must_be_provided_to_update_the_password(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;

    app.put("/password")
        .acting_as(&user)
        .from("/profile")
        .form([
            ("current_password", "wrong-password"),
            ("password", "new-password"),
            ("password_confirmation", "new-password"),
        ])
        .await
        .assert_invalid(&["current_password"])
        .assert_redirect_to("/profile");

    Ok(())
}
