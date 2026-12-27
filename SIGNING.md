# Code signing policy

Athilia Launcher 0.1.1-beta is currently distributed without Windows Authenticode signatures. No certificate provider has approved this project yet.

[Hiwiku](https://github.com/Hiwiku) maintains the repository, reviews changes and approves releases. The [release workflow](.github/workflows/release.yml) builds the Windows executable and NSIS installer from the tagged source and publishes SHA-256 checksums alongside the installers.

Checksums help detect a corrupted download. They cannot establish publisher identity if the release channel itself is compromised.

[Privacy policy](PRIVACY.md)
