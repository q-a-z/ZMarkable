ZMarkable Installer 0.7 · switching systems on Paper Pro

Open ZMarkable Installer.app on an Apple Silicon Mac. Keep the application
in a writable directory. Its sibling folder ZMarkable Data/Backups holds
SHA-256 named copies of previous boot images. They contain no backup of the
document volumes. Keep independent backups, particularly before stock updates
which can replace the whole of B.

New tablet

Read First connection before enabling developer mode. Enabling it
erases local files. Back up first. Follow the manufacturer guide (https://support.remarkable.com/articles/Knowledge/Developer-mode).
With stock running, connect USB and choose Sign in via USB. Verify the
host and enter the stock password in Terminal. Keep the session open during
installation. If you already have working key access to stock, skip this
step. Choose Check tablet before selecting any ZMarkable options. Stock credentials do
not belong to ZMarkable. A factory software version may fail the exact
kernel and layout checks. Keep the device in stock if a check fails.

Requirements

- macOS 13 or later, Apple Command Line Tools providing /usr/bin/python3,
  system OpenSSH and an authenticated USB session to stock at 10.11.99.1.
  A new tablet does not require an existing user key.
- Unlocked reMarkable Ferrari, confirmed boot A, no pending update or recovery,
  battery at least 30%, stock kernel matching the local reference.
- B starts at sector 8593442 and spans 8388608 sectors. Its clean ext4 must
  have 142889 blocks of 4096 bytes. Updating requires room for a second FIT
  plus 4 MiB working space, counting blocks available to root.
- This ad hoc signed arm64 app is intended for compatible Paper Pro tablets.
  It is not notarized. The installer never provisions access to stock A.
  It requires a working stock SSH login before you can configure B.

First setup

Leave both switches off for a local-only install. USB networking and the
Web feature do not require an SSH user key. To enable key-only access to B,
turn on SSH. One compatible RSA .pub is selected automatically. Choose from the list if several are available (2048 or 3072 bits). Never select a
private key. The Mac converts the public key to the firmware's PEM format.

For rmfakecloud supply the HTTPS DNS hostname on port 443 and a trusted
DER CA certificate (.der or .cer, 4096 bytes maximum). Get the root from
a trusted source. The installer checks the file format and CA constraint
offline. Certificate chain and hostname checks run on the tablet at connection
time. Use Link with code on the tablet to explicitly register a new device.
New cloud-enabled installations permit that registration request. Library
uploads remain disabled. Migrated 0.1 installations keep strict read-only
mode. No password or device token is entered into the Mac installer.

Setup choices are preserved on upgrade. Changing owners and migrating a
local-only library to a new primary endpoint are outside this release.
The catalog and workspace depend on the original binding. For a 0.1 upgrade
the installer requires a unique public key, CA, endpoint and matching binding
in the existing FIT. Inconsistent or missing values stop the update.

Setup Assistant on the tablet

With a new, empty settings vault the first launch opens Setup Assistant.
An upgrade with existing settings opens the usual start page. Open Settings
and tap Setup Assistant below the settings grid to revisit it. The tablet
saves the step in its encrypted settings record. Wait for Saving to clear
before restarting. After an interruption the guide resumes at the step,
without restoring incomplete form input.

- Use Skip to move on or Skip remaining to jump to the summary.
  Finish closes the guide. Applied settings are retained even on Back.
- The local name appears in About and does not change any network hostname.
  Continue accepts the name. The light control adjusts the current session.
  Use Writing settings to choose the default pen. Practice ink is temporary.
- Choose a network or stay offline. Back to setup leaves the network
  and account forms. Use Account & HTTPS server to link a configured account.
  Remote access offers SSH settings if a public key is provisioned. Web
  remains optional. Turn it on explicitly and use the quick panel to pair.
  Mirroring is hidden during setup.
- Try a swipe, check connection status and finish. The guide stores no
  network password, pairing code, private key or cloud token of its own.

Remote access after installation

Open Settings → Remote access in B. Choose a username, TCP port (except
8443), and USB only or USB + Wi-Fi. Applying changes restarts the server
and disconnects active SSH sessions. Authentication remains key only.
The SSH host key is newly generated each boot. Verify it over USB.

On Mac, choose … → Manage access on a tablet running ZMarkable with ZMarkable on Home. The
installer finds regular compatible .pub files in ~/.ssh. A single key is
preselected. For several keys choose by file name and fingerprint. You can
also browse for a different file. Select Send to tablet and compare the ten
characters shown on both screens. No Web code or server fingerprint entry
is required. Select Trust key only for a matching request that you started.

Alternatively use SSH key in an already paired Web browser. Select a
single OpenSSH RSA .pub, 2048 or 3072 bits with exponent 65537. Compare
the SHA256 fingerprint with ssh-keygen -lf on your computer. Use Settings →
Remote access → Review incoming key on the tablet to trust or reject
the proposal within three minutes. Web cannot approve keys remotely.
Turn Web off when finished. One added key can coexist with the original
installer key. Older firmware may ignore these changes after rollback.

Workflow

1. Connect the tablet while stock A is running. Select Check tablet.
2. Review Install ZMarkable or Update ZMarkable. Triple press is
   required. On first installation choose reMarkable OS (A) or ZMarkable (B)
   as the default. Updates preserve the saved choice. Read the XOVI warning
   before confirming. Keep USB connected until verification completes.
3. Start ZMarkable requests a B boot. Wait for Setup Assistant or Home.
   The default takes effect on first B start. To change it later use
   Settings → Power & sleep → Launcher · Default OS. Three short presses
   switch to the other OS without changing this preference. Leave roughly
   a third of a second between presses. Allow stock about a minute to confirm
   startup. Wait for confirmation before restarting A again, particularly
   when B is the default. Save PDF annotations and close tool menus first.
   A blank or unchanged E Ink screen can persist during the restart.
   Stay in stock OS exits the installer without requesting a boot.
4. After an update select Roll back… to restore the previous ZMarkable
   firmware. Keep the adjacent ZMarkable Data directory when moving the app.
   The backup, device storage table and owner must match. This one-step
   rollback retains today's data. It cannot reverse a schema migration.
   It does not uninstall ZMarkable or restore a factory slot B.

The installer will not overwrite a partially provisioned layout. On any
interruption, keep stock A running and inspect B and the boot selector before
repeating operations. A partial first installation or leftover temporary FIT
may require manual recovery. Never format B to clear this condition.

Power button and recovery

On clean stock the installer adds zmarkable-launcher.service and its enable
link under /usr/local/lib/systemd/system, briefly remounting the root volume
writable when necessary. It uses stock evtest and a monitor under
/home/root/.zmarkable-launcher. It does not patch xochitl. A recognized
XOVI monitor uses the existing service instead. Its original main.sh is
saved as /home/root/xovi-tripletap/main.sh.pre-zmarkable. Unknown handlers
stop the installation. Three presses now switch OS instead of launching XOVI.

Each monitor checks the exact B image before switching. After interruption
stay in A and select Check tablet. If the image is intact but the monitor
is missing or outdated, select Repair switching. If the root filesystem
does not return to read-only, stop and inspect before proceeding.

To explicitly remove the shortcut after verification, use … → Restore XOVI
gesture or Remove power shortcut. Set A as default first. B remains
installed. To enable switching again, connect the Mac and use Check tablet.
Rolling back to a version without this feature restores the old gesture.
Use the Mac to start such an older version.

The 0.7 installer is locally tested with temporary files and simulated
system services. The standalone service on factory hardware and automatic
return to a default B require device validation.

Firmware and storage

The SwiftUI app invokes a bundled Python backend in isolated mode. The FIT
contains a 660-byte versioned storage record and a 5256-byte public profile. The backend fills the record
from B and updates the kernel SHA-256 without a Zephyr toolchain on the client.
The offsets and digests come from the build manifest. These digests verify
integrity, not publisher identity. The existing firmware checks for the UUID,
inode, extents and markers still run at boot.

First install requires a stock kernel symlink and no managed containers. It
checks that the entire 3 GiB range outside ext4 is zero before placing two
guard sectors. It creates private settings, cloud, cloud2, ink and content
files, including the initial UI package. Updates leave these inodes in place
and compare their hashes before and after the kernel swap. The extended
library is checked by its guards, not by hashing the entire library on update.
The old kernel stays in place until the staged replacement passes verification.

Developer build from ferrari-os

Use the already prepared reader dependencies, Zephyr SDK, stock DTBs,
and build dependencies from this checkout. No owner public key or cloud headers are needed.

bash installer/firmware.sh
bash installer/build.sh
/usr/bin/python3 installer/test_engine.py -v

The app is built under build/desk/installer. Tests use synthetic metadata
and temporary files. They do not operate on a tablet.

Components supplied by your tablet

This build reads the display bridge bitstream, the matching display waveform and four hardware trees from stock A over USB. The Mac reconstructs and verifies the entire firmware image in memory before installation. If the stock version or any component fails verification, installation stops. No external download is required for this step. Keep local boot backups private, since they can contain these components and device configuration.
