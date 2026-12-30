# Releasing

Versions follow Warracker's style: plain [semantic versions](https://semver.org) such as `0.1.0`, without a `v`, with a matching section in `CHANGELOG.md`.

1. Set `version` in `Cargo.toml` and run `cargo build` so `Cargo.lock` follows.
2. Add `## x.y.z - YYYY-MM-DD` to `CHANGELOG.md`; update the version in `.env.example`.
3. Commit and push to `main`. CI does not run on pushes or pull requests, so run `cargo test` locally (or start the workflow by hand from the Actions tab).
4. Tag that commit and push the tag:

```bash
git tag x.y.z
git push origin x.y.z
```

The tag publishes the image as `x.y.z` and `latest`; on GitHub it also creates the release from the changelog section. A tag that differs from `Cargo.toml` fails.

Deploy by the version number, not `latest`, so that rolling back means putting the previous number back.
