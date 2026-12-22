use laravel::db::Transaction;

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("logmind_settings", |table| {
            table.id();
            table
                .foreign_id("user_id")
                .unique()
                .constrained()
                .cascade_on_delete();
            table.string("ollama_url");
            table.string("ollama_model");
            table.timestamps();
        })
        .await
}
