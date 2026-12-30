# Security

Please report vulnerabilities privately through the repository's security advisories ("Report a vulnerability"), not in a public issue. Only the latest release is supported.

## What to keep in mind

- The server holds a Warracker password; anyone who can call its tools can change and delete that user's warranties.
- In HTTP mode the bearer token is the only protection and the traffic is not encrypted. Bind it to a trusted network or put a TLS proxy in front. Do not expose it to the internet.
- An agent reads text from invoices and notes. Treat it as untrusted, and keep confirmation prompts for the `delete_*` tools.
