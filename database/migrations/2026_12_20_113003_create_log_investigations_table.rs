use laravel::db::Transaction;

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("log_investigations", |table| {
            table.id();
            table.foreign_id("user_id").constrained().cascade_on_delete();
            table
                .foreign_id("error_group_id")
                .constrained()
                .cascade_on_delete();
            table.string("fingerprint");
            table.string("model");
            table.string("status").default("pending");
            table.text("summary").nullable();
            table.json("symptoms").default("[]");
            table.json("root_causes").default("[]");
            table.string("confidence").nullable();
            table.text("confidence_reason").nullable();
            table.json("supporting_entry_ids").default("[]");
            table.json("next_steps").default("[]");
            table.json("possible_solutions").default("[]");
            table.big_integer("occurrence_count_at_run").default(0);
            table.text("error_message").nullable();
            table.timestamps();

            table.index(["user_id", "created_at"]);
            table.index(["error_group_id"]);
            table.index(["user_id", "fingerprint"]);
        })
        .await
}
