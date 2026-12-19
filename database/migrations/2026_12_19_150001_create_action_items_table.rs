use laravel::db::Transaction;

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("action_items", |table| {
            table.id();
            table.foreign_id("user_id").constrained().cascade_on_delete();
            table.foreign_id("inkling_id").constrained().cascade_on_delete();
            table.string("title");
            table.string("due_hint").nullable();
            table.boolean("completed").default(false);
            table.timestamp("completed_at").nullable();
            table.timestamps();

            table.index(["user_id", "completed"]);
            table.index(["inkling_id"]);
        })
        .await
}
