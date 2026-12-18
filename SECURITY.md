# Security policy

GladTerm is in pre-release development. There is no supported stable release branch yet. Include the output of `gladterm --version`, the affected platform and whether the session was local, remote or read-only in a report. Builds from a Git checkout print their commit after the version.

## Reporting privately

Sign in to GitHub and [report a vulnerability privately](https://github.com/gladoffice/gladterm/security/advisories/new). You can also choose **Security → Report a vulnerability** in the GladTerm repository. If the form is unavailable, ask the maintainers for a private channel without disclosing details publicly. Do not post sensitive reports in a public issue or pull request.

Describe the affected component, expected behavior, observed impact and a minimal example using disposable data. Omit credentials, session logs, private prompts, socket paths, machine names and pairing codes. Use only systems and test accounts you control.

## Trust boundaries

- A session can outlive its window. Closing a tab normally detaches it. End the session explicitly when the program should stop.
- Review who controls a session before entering input. Keep remote access and mobile control disabled unless needed. Use the [remote guide](docs/remote.md) and [mobile guide](mobile/README.md).
- Run only trusted startup scripts, plugins and automation clients. They may read terminal content, modify drafts or perform actions with the user's permissions.
- Managed Chat may retain plaintext events on the host. Review terminal output, screenshots and logs before sharing them.
- Use the original CLI for sign-in and permission prompts. Never put provider credentials in GladTerm reports or test fixtures.
