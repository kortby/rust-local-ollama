use laravel::db::Transaction;

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("inklings", |table| {
            table.id();
            table.foreign_id("user_id").constrained().cascade_on_delete();
            table.text("raw_content");
            table.string("status").default("pending");
            table.string("title").nullable();
            table.text("summary").nullable();
            table.string("kind").nullable();
            table.json("tags").default("[]");
            table.json("entities").default("[]");
            table.text("error_message").nullable();
            table.timestamp("organized_at").nullable();
            table.timestamps();

            table.index(["user_id", "created_at"]);
            table.index(["user_id", "kind"]);
        })
        .await
}
