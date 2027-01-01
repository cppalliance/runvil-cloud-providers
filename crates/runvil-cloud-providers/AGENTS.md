# runvil-cloud-providers

Fetches remote cloud provider model listings, merges checked-in overrides, and emits a schema-validated JSON model sheet. Refuses to run model inference, fetch arbitrary web pages, or depend on Runvil runtime crates. One file per provider holds that provider's descriptor, auth, fetch, normalization, and taxonomy. Failed provider fetches degrade to stale or unavailable slices instead of failing the build, while any schema violation aborts output writes.
