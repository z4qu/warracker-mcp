# Releasing

Versions follow Warracker's style: plain [semantic versions](https://semver.org) such as `0.1.0`, without a `v`, with a matching section in `CHANGELOG.md`.

1. Set `version` in `Cargo.toml` and run `cargo build` so `Cargo.lock` follows.
2. Add `## x.y.z - YYYY-MM-DD` to `CHANGELOG.md`; update the version in `.env.example`.
3. Commit and push to `main`. Forgejo checks and builds, but publishes nothing. GitHub does not run on pushes or pull requests (start it by hand from the Actions tab if needed).
4. Tag that commit and push the tag:

```bash
git tag x.y.z
git push origin x.y.z
```

The tag publishes the image as `x.y.z` and `latest`; on GitHub it also creates the release from the changelog section. A tag that differs from `Cargo.toml` fails.

Deploy by the version number, not `latest`, so that rolling back means putting the previous number back.
