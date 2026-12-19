use app::models::User;
use laravel::testing::prelude::*;

#[laravel::test]
async fn the_profile_page_is_displayed(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;

    app.get("/profile")
        .acting_as(&user)
        .await
        .assert_ok()
        .assert_inertia()
        .component("profile/Edit");

    Ok(())
}

#[laravel::test]
async fn profile_information_can_be_updated(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;

    app.patch("/profile")
        .acting_as(&user)
        .form([("name", "Test User"), ("email", "test@example.com")])
        .await
        .assert_valid(&[])
        .assert_redirect_to("/profile");

    let user = User::find(user.id).await?.expect("the user exists");
    assert_eq!(user.name, "Test User");
    assert_eq!(user.email, "test@example.com");
    assert!(user.email_verified_at.is_none());

    Ok(())
}

#[laravel::test]
async fn the_email_verification_status_is_unchanged_when_the_email_address_is_unchanged(
    app: Application,
) -> laravel::Result<()> {
    let user = User::factory().create().await?;

    app.patch("/profile")
        .acting_as(&user)
        .form([("name", "Test User"), ("email", user.email.as_str())])
        .await
        .assert_valid(&[])
        .assert_redirect_to("/profile");

    let user = User::find(user.id).await?.expect("the user exists");
    assert!(user.email_verified_at.is_some());

    Ok(())
}

#[laravel::test]
async fn the_user_can_delete_their_account(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;

    app.delete("/profile")
        .acting_as(&user)
        .form([("password", "password")])
        .await
        .assert_valid(&[])
        .assert_redirect_to("/")
        .assert_guest();

    assert!(User::find(user.id).await?.is_none());

    Ok(())
}

#[laravel::test]
async fn the_correct_password_must_be_provided_to_delete_the_account(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;

    app.delete("/profile")
        .acting_as(&user)
        .from("/profile")
        .form([("password", "wrong-password")])
        .await
        .assert_invalid(&["password"])
        .assert_redirect_to("/profile");

    assert!(User::find(user.id).await?.is_some());

    Ok(())
}
