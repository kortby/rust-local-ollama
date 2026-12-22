use laravel::db::Transaction;

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("error_groups", |table| {
            table.id();
            table.foreign_id("user_id").constrained().cascade_on_delete();
            table
                .foreign_id("log_source_id")
                .constrained()
                .cascade_on_delete();
            table.string("fingerprint");
            table.text("signature");
            table.text("sample_message");
            table.string("severity");
            table.string("service").nullable();
            table.big_integer("occurrence_count").default(0);
            table.timestamp("first_seen_at").nullable();
            table.timestamp("last_seen_at").nullable();
            table.boolean("is_spike").default(false);
            table.string("spike_note").nullable();
            table.json("correlations").default("[]");
            table.timestamps();

            table.unique(["log_source_id", "fingerprint"]);
            table.index(["user_id", "occurrence_count"]);
            table.index(["user_id", "fingerprint"]);
        })
        .await
}
