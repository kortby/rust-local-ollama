use laravel::db::Transaction;

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("log_entries", |table| {
            table.id();
            table.foreign_id("user_id").constrained().cascade_on_delete();
            table
                .foreign_id("log_source_id")
                .constrained()
                .cascade_on_delete();
            table
                .foreign_id("error_group_id")
                .nullable()
                .constrained()
                .null_on_delete();
            table.big_integer("line_number");
            table.string("severity");
            table.string("service").nullable();
            table.timestamp("timestamp").nullable();
            table.text("message");
            table.text("raw_line");
            table.string("trace_id").nullable();
            table.string("request_id").nullable();
            table.boolean("is_malformed").default(false);
            table.timestamps();

            table.index(["user_id", "severity"]);
            table.index(["log_source_id", "line_number"]);
            table.index(["error_group_id"]);
            table.index(["user_id", "timestamp"]);
            table.index(["user_id", "trace_id"]);
        })
        .await
}
