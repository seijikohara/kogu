# Kogu

## Install

| Requirement | Value |
| --- | --- |
| Mac | Apple silicon. Kogu does not support an Intel processor. |
| macOS | 14 or later. Development and tests use macOS 26, and earlier versions are untested. |

### Install with Homebrew

1. Run the command:

   ```sh
   brew install --cask seijikohara/tap/kogu
   ```

2. [Approve the app](#approve-the-app).

| Task | Command |
| --- | --- |
| Update the app | `brew upgrade --cask kogu` |
| Remove the app | `brew uninstall --cask kogu` |
| Remove the app, your settings, and the data of the earlier versions | `brew uninstall --zap --cask kogu` |
| Install the nightly build | `brew install --cask seijikohara/tap/kogu@nightly` |
| Update the nightly build | `brew upgrade --cask kogu@nightly` |

- **Release:** The cask contains a new release within one day.
- **Nightly build:** The build contains the latest commit of the `develop` branch. `brew upgrade` skips the build unless you name the cask, because the build has no version.
- **One cask:** You can install only one of the two casks at the same time.

### Install without Homebrew

1. Download a build:

   | Build | Content | Download |
   | --- | --- | --- |
   | Release | The latest release, from the `main` branch | [`Kogu-arm64.zip`](https://github.com/seijikohara/kogu/releases/latest/download/Kogu-arm64.zip) |
   | Nightly | The latest commit of the `develop` branch | [`Kogu-nightly-arm64.zip`](https://github.com/seijikohara/kogu/releases/download/nightly/Kogu-nightly-arm64.zip) |

2. Open the archive.
3. Move **Kogu** to the **Applications** folder.
4. [Approve the app](#approve-the-app).

> [!NOTE]
> Kogu does not update itself. To update the app, repeat the steps.

### Change from Kogu 0.0.6 or earlier

Kogu 0.0.6 and the earlier versions are another app with the same name.

1. If you set up the privileges of the Network Scanner, open **System Settings** > **General** > **Login Items & Extensions**, and turn off **Kogu**.
2. Quit the earlier Kogu, and move the app to the Trash. Homebrew does not replace an app that Homebrew did not install.
3. [Install Kogu](#install-with-homebrew).

| Part of the earlier version | Replacement |
| --- | --- |
| Network Scanner, Wi-Fi Analyzer, and Network Interfaces | [Vicinity](https://github.com/seijikohara/vicinity) |
| Settings, pins, and history | None. Kogu starts with its own settings. |
| Windows and Linux | None. [Kogu 0.0.6](https://github.com/seijikohara/kogu/releases/tag/v0.0.6) is the last version for both systems. |

### Approve the app

macOS blocks the first start of Kogu, because Apple has not notarized the app.

- **Reason:** The notarization needs a paid Apple Developer account, which the project does not have.
- **Repetition:** macOS asks again after each update, because macOS cannot recognize two builds as the same app.

> [!IMPORTANT]
> Approve the app only if you trust the repository.

1. Open **Kogu**. macOS shows a warning.
2. In the warning, select **Done**, not **Move to Trash**.
3. Open **System Settings** > **Privacy & Security**.
4. Under **Security**, select **Open Anyway** next to the message about Kogu. The button disappears about one hour after step 1.
5. Enter your login password.

Apple describes the steps in [Safely open apps on your Mac](https://support.apple.com/en-us/102445).

### Verify the download

GitHub signs a record of the origin of each build.
Before you open the archive, run the command to make sure that the repository produced your download:

```sh
gh attestation verify Kogu-arm64.zip --repo seijikohara/kogu
```

- **Nightly build:** Use the name of the nightly archive, `Kogu-nightly-arm64.zip`.
- **Error:** If the command reports an error, delete the archive, and download the archive again.

## First steps

## License

- **Kogu:** [MIT license](LICENSE)
- **Dependencies:** The app contains the licenses in `Contents/Resources/ThirdPartyLicenses.txt`.
