# Ask Bill without a desktop

From the workspace root, run the [Foundry example](examples/foundry.rs).

```sh
cargo run --locked -p mallard-bill --example foundry
```

The example connects to a local simulation, discovers one column, runs a four-row preview and asks Bill to repeat the read and cite it. It needs no account.

To try your Foundry model with the same synthetic data, set `FOUNDRY_URL` and `FOUNDRY_TOKEN` in your environment. The next command uses model quota. It defaults to Gemini 4 Neon at xhigh. Set `MALLARD_ASK_MODEL` to choose another model.

```sh
cargo run --locked -p mallard-bill --example foundry -- --live-model
```

To try your own dataset, pass its full path. This uses Foundry compute and model quota. Bill can see the schema and query results, so choose a dataset you can share with your model.

```sh
cargo run --locked -p mallard-bill --example foundry -- --live "/Space/Project/dataset"
```

## Embed Bill

Use `Foundry::new` once per connection. Its clones share the metadata cache. Use `resource` and `columns` to inspect a table and `query` to read Arrow batches.

Create a model with `mallard_model_foundry::connect`. Pass it and the source to `Bill::new`. Reuse the same Bill for follow-ups in one conversation. Start a fresh one when the user changes connections or credentials.

`bill.ask(question, &cancel).await?` returns the reply in `text`. Match `detail.journey.step_ids` to `detail.steps` by `started.id` to show the SQL behind each citation. A clarification can have no citations. For streaming text and tool progress, use `ask::Ask::run`.
