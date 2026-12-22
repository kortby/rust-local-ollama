use laravel::db::Transaction;

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("log_sources", |table| {
            table.id();
            table.foreign_id("user_id").constrained().cascade_on_delete();
            table.string("display_name");
            table.string("stored_path");
            table.big_integer("byte_size").default(0);
            table.big_integer("bytes_processed").default(0);
            table.string("status").default("queued");
            table.big_integer("total_lines").default(0);
            table.big_integer("error_count").default(0);
            table.big_integer("warning_count").default(0);
            table.big_integer("info_count").default(0);
            table.big_integer("malformed_count").default(0);
            table.json("services").default("[]");
            table.json("timeline").default("[]");
            table.text("error_message").nullable();
            table.timestamp("ingested_at").nullable();
            table.timestamps();

            table.index(["user_id", "created_at"]);
        })
        .await
}
