# Choices

Engineering choices sessions made on their own, dated, with the reason; newest first, append-only.
They stand until the owner says otherwise. Owner decisions are in [decisions.md](decisions.md);
this file was split from it on 2026-12-16 (owner decision "decisions and contracts"), the entries
moved unchanged.

## 2026-12-25: taken by session check-a (keys of a snapshot that there is not, G38)

- **A key of a snapshot that there is not makes its folder *damaged* and its file only *unverified*:** of a file the answers were right in 152 of 2166
  tried cases of inodes and extents, as the key was an older version or another subvolume's; the disk counts as damaged with either.

## 2026-12-25: taken by the manager session (what the first run of the screens on the tablet showed)

- **"Open in the file browser" names the system's file browser** (`MainActivity.files`), and leaves it open only where neither of its two
  packages is there: on the owner's tablet three apps say that they take a root, a code editor among them, and Android asked which one.

## 2026-12-25: taken by session damage-d9 (the thread of `front`)

- **Whether our app is in front is told by a thread of its own,** `abfs-front`, in order; not from the main thread, as the entry below has it: the rule that no
  call into Rust runs there has no exception.

## 2026-12-25: taken by session damage-d9 (after the review of the notifications)

- **Whether our app is in front is told from the main thread,** the one call into Rust that is: it takes two short locks and waits for nothing. On the
  worker thread it waited for a slow disk's open, and what was refused meanwhile counted as seen. Before the library is loaded the notifications' own thread tells it.
- **Android is asked whether the service has its place** (`getForegroundServiceType`), in place of a flag of ours: with the battery use "Restricted" it ignores the start silently.
- **A refusal held back for the ten seconds is told when they are over,** without waiting for other news.
- **The question for the permission counts as asked once there is an answer, or after the second time** (`asked for notifications: no`, `once`, `yes` in the settings file). The second
  time is the next start or return of the app, not at once: something else took the screen, perhaps Android's question about a stick.
- **The plain text has a line for each kind of refused file,** the ones of the first screen; not the report, which has the log.

## 2026-12-25: taken by session damage-d9 (the notifications)

- **No file is named in a notification,** as a locked device may show it to others; the decisions do not ask for a name. The one of the disk has the
  disk's name, which the owner wants there; the one of a refused file has no name at all.
- **The one of the disk is there while a disk is held open,** a locked one too, and not for a stick that we cannot read, though the decision names that:
  nothing of such a stick is open, so there is nothing to keep the app running for. For the owner.
- **Nor once the engine has stopped:** only a new start of the app helps then, and the service would stand in its way. Nor after the unplug, where
  plan-damage section 6 wanted the last state to stay: the app is not to be kept for it. Our screen still has it.
- **What needs attention comes first,** then file system, size, "open, read-only": folded up only the first line is seen. "No damage recorded" is left out:
  without its second sentence it would promise too much. The size is counted as Android does (1 GB is 1,000,000,000 bytes).
- **The one of a refused file is one, without a sound,** in a channel of normal weight, so that it is not among the silent ones. Of several kinds it
  has the one whose warning the screen shows first. It is renewed for a further refusal after ten seconds at the earliest (a guess, not measured).
- **Seen is what was refused by the time our app is on the screen:** the warning lies over it then.
- **For every kind with a warning,** damaged ones too, not only the unverified ones of the decision: the warning is there and leads to the rescue.
- **`startService` in place of `startForegroundService`:** no crash if the disk goes first (plan-damage section 11).
- **Without the service there is no notification of the disk,** not an ordinary one in its place: that would stay behind if Android ends the process.
- **The question for the permission is kept in the settings file as asked,** so it comes once, whatever the answer. A file of an earlier build is
  not read (G40). The tablet scripts grant the permission first, as the question would lie over what they press.
- **Android's own icons,** as no binary file comes into the repository without the owner.
- **Two waiting threads, not one:** the roots and folders are told of a worse disk at once, notifications at most once a second.

## 2026-12-25: taken by session damage-d8 (after the second review of the rescue place)

- **A refused file leads to the rescue of its own disk,** in place of all disks that can have it (below, *the screens of the rescue*): the refusal
  carries the number of the disk's open (`AppError::place`). If that disk is gone there is no offer. The button names the disk where files of
  several can be reached, with its UUID and device where two have the same name.
- **One warning of each kind waits, the newest,** and of the two about files that cannot be verified, which have the same line on the first
  screen, the one with something to decide comes first. The other one's line is there once such files are allowed.
- **"At least" for good once the number of bytes gone without a trace changed after the open:** what was read before may miss more than that.
  Of two equal numbers of whole reads the one that says less stays.

## 2026-12-25: taken by session damage-d8 (after the review of the rescue place)

- **`.unverified` only where no loss could go unnoticed** (`Doubt::unchecked` is false), the rule of the option for unverified files. Any other
  such file is `.incomplete`, and its number "at least": the lost part would read as zeroes with nothing to tell it by.
- **Of two numbers of missing bytes the larger stays,** also after a later copy with fewer gaps: the copy that somebody kept may be the earlier one.
- **A number in the name only where two would be the same,** from that listing on until the disk is closed. Always would be simpler, but it would
  stand in every rescued file's name for something rare.
- **A listing judges each inode and each entry once, and for at most 10 s;** what is left is `.incomplete`. A bound of time, not of number: the
  harm is that other calls wait, and how long one judgement takes depends on the disk. The 10 s are a guess, not measured.
- **Extents marked as lost are counted once, as before:** the engine counts them among the inode's sectors like any other extent, so they are
  not in `Volume::missing`. Read in the source and seen in `tests/rescue.rs`.

## 2026-12-25: taken by session damage-d8 (the screens of the rescue)

- **The warning before the rescue is the one there was:** the same screen, the same second before its button can be pressed, the same Cancel. It
  is no warning about a file, so closing it does not silence those, and none of them takes its place: a refusal waits behind the line on the first screen.
- **A refused file leads to the disks that can be rescued, not to its own:** the screens do not know which file or disk was refused (G40). With one
  such disk there is one button, with several each has the disk's name.
- **A damaged file brings a warning of its own** ("This file is damaged or could not be read."), once like the others, only if the rescue place
  gives something of it: not for a disk that is gone, a device that does not answer or a missing key (`AppError::rescuable`).
- **The card says where the files are as long as the rescue is on,** so that it is there also if no app could be opened. Java is not asked for more.
- **"Show all files" stays for this open of the disk,** also when the rescue is ended and begun again; another open begins without it.
- **If the disk goes while the warning is open,** the warning stays and says so, with Close alone. The same disk plugged in again is another open:
  its button is beside it.

## 2026-12-25: taken by session report-page (the report on a page, the advice on a damaged disk)

- **The advice is a sentence of its own** (`texts::COPY_FIRST`), put behind the damage of every disk but one that cannot be opened: there
  the damage is said alone. A locked disk keeps it, as its files can be copied where the key is known; so does one that is unplugged or
  closed.
- **The app's name in the bar is drawn smaller if it does not fit on one line,** in place of a break inside the word. Only this title: the
  others have words to break between, or are short.
- **The report scrolls as one text, not in pages:** it is read from top to bottom, and a page of 50 lines would be about 50 of them. Lines wrap,
  so egui's rows of one height do not fit: where each line is gets measured once, 8 KiB of text in a frame, and then only the lines on the
  screen are laid out. The longest report is measured after 12 frames.
- **The page lies over the settings,** as a warning does, so Back finds them where they were. The share button stays at its bottom.
- **The text goes with the press** (`Action::ShareText`), so that what is shared can only be what is shown.
- **No "Refresh":** Back and "Read the report" make a new one.
- **"Share the report" stays in the settings** beside the new button: the decision says that the report can be read first, not that it must.

## 2026-12-25: taken by session damage-d8 (the rescue place)

- **The id says how a file is rescued and as what it was named** (`UUID:zeroes:incomplete:subvol:inum`), five parts where a normal id has three: so
  neither is ever taken for the other, a file is never read in another way than its name told, and D7 adds a word, not a form.
- **A file under its own name or called unverified is read strictly also there.** Zeroes come only under `.incomplete`. A read that fails
  makes it `.incomplete` from the next listing on.
- **A file that could not be read is `.incomplete` too,** as the decision names only damaged and unverified ones: the careful name of the two.
- **All folders are shown, only the known files:** which folder has a damaged file is not known without reading everything.
- **The switch hangs on the open's number, not on the disk's id,** and lies outside the engine thread: gone with the close, a replug and a restart,
  and a press does not wait for a slow disk.
- **Offered by the state of the disk, not by its list:** a list also has files of a stick that was pulled out, which is no damage.
- **Bytes that could not be judged count as missing,** as they are given as zeroes. The number is "at least" also if the engine cannot tell what is
  gone without a trace. A later, shorter read does not take a whole number back.
- **A file already open there reads on after the switch goes off,** as with the option for unverified files; after the close it fails for good.
- **No Java:** the wait of `UsbVolumes.worse` ends for the switch as well, and Java notifies the roots and folders as before.

## 2026-12-25: taken by session damage-d5 (what other apps are told of damage)

- **Damage of the index and damage of a file's data are kept apart** (`Damage::index`, `Sign::WrongData`), as the plan gives folders a line only
  for the first. An extent that is not there is damage of the index; one that a writer marked as lost is damage of that file: the index says
  so and is right. A failed read alone counts for no folder: a node that could not be read leaves a sign of its own.
- **A folder is listed as far as it can be read** (`Volume::list_dir`): past an entry that cannot be read, and on behind a node that cannot be read.
  After a failure it asks the btree whether an entry is next: if so, that one is left out and counted, whatever failed about it, also if it was
  a node of another btree. Only if the btree itself cannot say, a part of the folder is missing.
  `Volume::read_dir` stays strict, for the callers that compare trees.
- **A folder that misses entries says that first, then what is known of the disk.** The number is told only if each missing one was met
  and would be shown. A device node or a symlink that leads nowhere is in no listing, but a marked node on the way to it, or a journal not
  read whole, casts the same doubt on it as on a file: then the folder says that entries may be missing.
- **The damage comes before the device in the summary,** as the end of that line may be cut off.
- **Beside the name also what was known before a replug, above the folders not:** the first is what our screen says too; the second is about
  this listing.
- **An id with a subvolume that is not there is `NotFound` and no damage:** the engine counts a subvolume it looks up in vain as an error, also
  for an id that an app kept from before the subvolume was deleted on Linux. So for an id that nothing refers to, the subvolume's key is looked
  for first, without a word to the engine. If that cannot be told, the engine is asked as before.
- **A folder's parent that no listing named is found from the folder's inode,** which remembers its entry: a symlink with `..` in a folder that is
  listed first by an id an app kept needs it. The name of that entry is looked up as any other, and must lead back to the folder. If not,
  the symlink is left out as damaged or unread, and counted. `isChildDocument` still answers from what was listed or resolved, as
  the contract has it.
- **Java waits, Rust does not call it** (`UsbVolumes.worse`, one thread of its own): the contract forbids calls into Java, and the news comes
  from whatever app reads. It is told only when a state gets worse than was told, which can happen a few times for each open of a disk.
  What comes while Java is busy is one.
- **One address above those of all folders is notified,** not each folder: which ones are open only Android knows.
- **A locked disk has no line in its empty folder:** nothing is missing from it but the key.

## 2026-12-25: taken by session s7 (the script for the screens on the tablet)

- **egui itself tells where the buttons are,** by the tree it makes for screen readers, which the tests of the screens use already. So
  `tools/ui` has nothing for the script, and a button that is added is in the line by itself. The debug build makes that tree in every frame, so
  its times are a little longer than a release build's.
- **The lines go to logcat alone,** not into the log kept in memory: they would push out what a report is for.
- **The script takes the buttons' names from `texts.rs`,** so a changed text does not break it.
- **It changes nothing in Java.** The places are those of the surface; on Android 15 and later that is the whole screen, so they are also those of
  `input tap`. On an older Android the taps would miss, and the checks fail.
- **Pictures are cut to the part the app draws on,** as the system's bars can show what other apps have to say. Notifications that pop up are off
  during the run: a tap could open one, and a picture show it.
- **Before each tap, key and picture it looks whether the app is in front,** and stops the check if not. On the Files app and the share sheet it
  only presses Back. Of the Files app's screen it asks whether `hello.txt` is there, and prints nothing else.
- **The tablet's settings as they were are in a file until they are put back,** so that also a run that was killed is made good by the next one.
- **An installed copy of the app is removed before,** as `usb-provider-smoke.sh` does after: the checks begin with the app's defaults.
- **The damaged image is the smoke image with one bit of a checksum changed,** by the script, which names the byte: the case that
  `tests/damage.rs` calls a node whose checksum alone is wrong, in the extents. Every file is refused then, and opens whole with the option.
- **The screen off and on comes last:** if the tablet has a PIN, the owner is needed there, and nothing else waits for that.

## 2026-12-25: taken by session s6-fix (the review of S6)

- **A closed warning stays away until the user was away.** After Cancel, Close or Back, a line with a button on the first screen leads to the
  warning; it comes over the screen again only once the app is back on the screen or a disk was opened anew. Another app that tries a
  hundred files must not block the screen. The line goes when such files are allowed (if it is about those) or a disk is opened anew.
- **"Open such files anyway" takes no press in the first second,** counted anew whenever the app comes back, and touches made before the
  warning was drawn are dropped. What it switches is kept, so a tap meant for something else must not reach it. Cancel works at once.
- **Java tells when the app is back** (`UiView.resumed`). Rust could only guess it from the time between two frames.
- **The warning comes only where it helps:** for a file that the option would open, or one whose losses cannot be noticed, which has its own
  text. A folder asked for as a file, or a file open from before the option, does not bring the button once the option is on.
- **An option switched off goes from the storage first:** the file that has it on is removed before the new one is written, without waiting for
  a write in hand, which then does not put its file in place. A file that is not accepted is removed at the start.
- **Without a thread to write them the settings are not written,** as the one that draws must not wait for the storage; the screens say so. For an
  option switched off the file is removed there all the same: that is short, and the safer side.
- **One try to open the disk, the root's address,** in place of the two of session s6: no other app may list the folder by an address of ours, and
  a grant for one document does not change that. If the Files app does not take it, the user is told where to look.
- **The notification is no choice of session s6:** the owner decided it (2026-12-22 Q6, 2026-12-24); plan-damage D5 and D9 build it.

## 2026-12-25: taken by session s6 (plan-goal6 S6, the actions behind the screens)

- **The settings file is good only to the letter:** the app compares it with the few texts it can write itself, so there is no parser, and no
  doubt can switch the option for unverified files on. The price: a version with other settings begins with the defaults.
- **If the settings cannot be written, the file is removed,** as the earlier one may have the option on that was just switched off. The
  change holds until the app ends, and the first screen and the settings say so as long as it is not saved.
- **A thread of its own writes the settings,** not the one that draws, on which the main thread can wait. The last one to write writes the newest.
- **The settings are read where the library is loaded** (`UsbVolumes.load`), as every way into it goes through there, also when Android starts
  only the provider. Other threads wait for that; the main thread never loads it.
- **A shared report has at most 96 KiB** of text, the oldest log lines left out and counted. Android passes about 1 MiB at a time, in UTF-16,
  and has the text of a share in the intent twice.
- **The disk is opened by its root's address, then by that of its top folder,** then the user is told where to look. The Files app declares
  both types in Android 10 and 16 (its manifests, read 2026-12-25). There is no try with the folder picker: it asks for something else.
- **The warning follows a count of refused opens and reads** in the snapshot, so nothing new calls the engine or Java. It comes once for all that was
  refused before the user looked or while it was open. If both warnings are due, the one with the button is shown.
- **Only `Unverified` brings a warning.** A file refused as `Damaged` or `Unread` is in the disk's list, as before: the texts are not about it.
- **The other app gets one sentence more,** the name under our icon ("bcachefs reader"), which is not the title on our screens
  ("androidbcachefs"); a test holds it to `strings.xml`.

## 2026-12-25: taken by session s5-fix (the review of S5)

- **The text of a caught panic is not in a release build's logcat,** only its place: it can hold names of files. This holds for the engine's
  panics too and takes the place of "it stays on stderr" (session s3-fix, 2026-12-24). The text goes straight to the engine's lines of the
  log in memory, so the full report still has it, the default one not. Debug builds, the debug APK's among them, print it as before. So does
  every build for a panic that nobody catches, as the process may end with it.
- **A tap may move 8 points and last 10 seconds.** Android's own buttons allow 8 dp and any time.
- **A new OpenGL context gets waiting touches with its second frame,** as egui finds what is touched by the frame before.
- **A refused USB device is asked for again** once it was detached, when the user taps the app's icon, or in a new process; not when Android
  makes the activity anew, nor when another disk is plugged in.

## 2026-12-25: taken by session s5 (plan-goal6 S5, the screens on Android)

- **The screen at rest looks for news twice a second,** without drawing, and only while the app is started. Rust does not call Java, and a
  read by another app changes a disk's state without Java knowing.
- **Window, touch and frame are separate calls,** all on the render thread in the order Android gave them, instead of one call with
  everything as the plan proposed: the window changes seldom, a touch must not be lost between two frames.
- **egui gets the area the system's bars leave free,** and black stays behind them with light icons, in light mode too: one theme in the
  manifest instead of Java that changes the bars.
- **Only the first finger counts.** A second one does nothing. A touch without a sensible place or cancelled by Android presses nothing.
- **Three frames in a row with an OpenGL error end the drawing,** as do a panic, no OpenGL and no usable font; it is not tried
  again before the process ends. After one bad frame everything is sent to the graphics chip again.
- **A panic while drawing is logged by its place only:** its text can hold names of files.
- **The activity is not made anew** for rotation, dark mode, density and text size (`configChanges`); if Android does it all the same, the
  screens' state is in the process.
- **Back on the first screen puts the app in the background** and does not end the activity, so the disks stay as they are. On Android 16
  and later it comes through the callback Android has for it, below through `onBackPressed`.
- **An action without its code says so** in a short message, by the way S6 uses for the real ones (`UiView.action`).

## 2026-12-25: taken by session s4 (plan-goal6 S4, the screens)

- **The screens are a crate of their own,** `tools/ui`, without the engine: it needs neither the engine's build nor its C libraries, and
  cannot make an engine call. `tools/app/rust/src/screen.rs` turns the snapshot into what it shows. A second crate, `tools/ui-sim`, is test equipment, as `usb-sim` is.
- **All texts of the screens are in one file,** `tools/ui/src/texts.rs`, and `state.rs` and `losses.rs` use them too, so the text screen,
  the report and the new screens say the same.
- **A setting changes on the screen when the app says it did,** not when it is pressed.
- **A list is shown 50 entries at a time,** with buttons to turn the page: a frame costs the same however long the list is.
- **A screen that is opened, and a page that is turned, begins at its top.** The first screen keeps its place, a list that grew too.
- **The warning about unverified files is a screen of its own,** not a window over another one: with large text on a small phone a window has
  too little room. Behind it the old screen comes back.
- **A state is said once, then its reason:** no kind of error before it on the screen (the log has it), and the device after it, small. A disk
  without bcachefs begins with what it looks like. Once the engine stopped, an open disk "cannot be read until the app starts again".
- **Contrast:** text has at least 4.5:1 to what is behind it, the outline of a control and a mark at least 3:1 (the numbers of WCAG 2.2, AA), in both
  looks; a test computes it from the style. egui's own light look has empty boxes nearly without an outline.
- **Every button has a name of its own for egui,** made of what it does and to which disk, list or warning. egui numbers widgets in the order
  they are drawn, inside `push_id` too, so a press held while a disk comes or goes would end on another disk's button. A button that moved away
  from under the finger is not pressed at all.
- **A list is copied a page at a time,** and copied again at most once a second while it changes; `Listed::changed` counts the changes, as an
  entry can change and the counts not. The second is chosen, not measured.
- **The setting for unverified files is only in the app's core** (`api::set_unverified_too`); the screen shows what the snapshot has. The texts that
  session damage-d12 put into `state.rs` are in `tools/ui/src/texts.rs` now, unchanged; the title and the rest of a warning are two pieces.
- **A file of which not all could be checked** has the warning without the button that allows it, and says so in the list.
- **Marks and icons are painted,** as a font may lack them, and damage differs from attention by its shape too, not by colour alone.
- **Appearance** (as the system, light, dark) is on the settings screen, as the owner chose for goal 6 (Q8). The log's own page is not.
- **The font of tests and pictures** is Ubuntu Light from the crate `epaint_default_fonts`, a development dependency only: it is
  locked, neither linked into the app nor copied into this repository.
- **Pictures of the screens** (`cargo run -p abfs-ui --example screens -- DIR`) are painted by a small painter of our own and written as
  uncompressed PNG, so no library was added for them.

## 2026-12-24: taken by session sonar (the tests on images in the coverage)

- **`scripts/sonar-reports.sh` runs the tests that need images too,** on images of its own below `$ABFS/images/sonar`, made anew each time,
  so that it does not change host-smoke's. The three images of the state test are made by the same commands as in host-smoke.sh.
- **All coverage runs are release builds,** the unit tests too: one report reads one profile, and host-smoke has only ever run the tests
  on images in release. Unit tests in a debug build stay in the host job of `ci.yml`. Only the crates of `tools/` are instrumented,
  not the engine.
- **The damage test runs whole, its case counts as they are.** The checks in its own process (a size change cut off, a relabelled root and
  others) seem to reach code that no other test does; that is from reading them, not measured. It has no smaller selection. Its
  cases run in child processes that the test kills when it is done with them, and a killed process writes no profile: what only
  they reach is not counted, though they take most of the test's time.
- **A test on images that did not run fails the script,** by the line each prints at its end, as in host-smoke.sh.
## 2026-12-24: taken by session damage-d12 (plan-damage D12)

- **The option "Open unverified files too" is in memory only** (the manager's word), of the app and not of a disk, so it is off again after
  the process ends: there is no settings screen yet that could keep it. `api::set_unverified_too`, for Rust only; the snapshot has its state.
- **What it changes: opening a file, also through a symlink.** Nothing else is refused as "cannot be verified": folders list
  without it, and what a listing leaves out stays left out. A folder is no file, so opening it as one fails as before.
- **A matter of the file, not of the disk** (the manager's word): a bad sector in one file does not end the option for the others. The worse
  of two kinds is told, so *unverified* can hide that something else on the way was not read; a doubt therefore says that
  beside its kind (`Doubt::unchecked`: not all of the way could be checked), and such a file is refused, as `Unverified`. A journal not read whole makes every file *unread*.
- **What the judgement can miss** (read in the code, not run): a marked node does not end it, only one that cannot be read, a lost root or an
  error of the engine does. What lies behind is not looked at, but the end itself is in the doubt, as *unread* or *damaged*, so the
  option never admits such a file. A node read well at the open and not when it is read again later fails the read: the engine gives an
  error for it, no hole and no end of file, and the file is judged again after an error elsewhere. The engine puts an empty btree in the
  place of a root it could not read only for btrees that no file's data, size or name comes from. So no way was found by which
  something unread looks like a hole.
- **A sector sum that cannot be used** (the manager's word): extents lost with a marked node read as a hole, and only the sum tells it. If the
  inode says that its sum is not kept up (`i_sectors_dirty`), a mark makes the file `unchecked` too and the option does not admit
  it. It stays *cannot be verified* in kind, list and counts.
- **Which marks count there** (read in the code): those on the file's extents, and also on the subvolume and the snapshots, which decide what
  extents are seen, on the inode, whose older version can have a larger size, on the list of unfinished operations, and a part of the
  journal, which can hold any of them. Not the names, which say nothing of the content, nor shared extents: a missing one is *damaged*
  without the sum. The pinned engine tests this flag and never sets it, so such files come from other versions, if there are any.
- **Space reserved or not written yet inside a file** (the manager's word): it counts in the sector sum and reads as zeroes, so where a newer
  extent lost with a marked node was written over it, or one flipped bit calls an extent not written, the sum still fits. A mark
  makes such a file `unchecked`; the marks that count are the same. Past the file's end it does not matter. The price: a preallocated
  file that is right does not open with the option either.
- **A list of unfinished operations that is destroyed leaves a file checked** (the manager's word): it is `Unverified` and opens with the
  option. All files ask that one list, so one lost node would else close every file of the disk. A file whose insert or collapse was
  half done may open then. A list that could not be read makes the file `unchecked`, as anything unread does.
- **`unchecked` goes with the refusal** (`AppError`) and with the entry in the list, so that a screen can tell when the button would do
  nothing; kind and text stay the same. In the list it goes with the worst kind, and is the last known of that kind.
- **Decided at the open.** The option is looked at when the open begins on the engine thread, and the handle keeps it until its release: a copy
  that runs goes on after a switch-off, and new opens are refused. An app that opens the file again for each read gets an
  error in the middle. A handle opened while it was off stays refused if its file becomes doubtful, also after a switch-on.
- **A handle opened with the option goes on after a switch-off,** also if its file becomes doubtful only then (the manager's word): the copy
  began under the option, and the file is in the list.
- **What the registry remembers does not depend on it** (names, symlinks, folders that miss entries), so a switch empties nothing.
- **Counted and listed as without it,** when the file is opened; also a file that becomes doubtful while such a handle reads it. An error
  in its data then makes the same entry a damaged one.
- **A half-done insert or collapse stays *damaged*,** also when the node that notes it is marked. If the note itself cannot be found, the
  file is *unverified* and opens with the option ([gaps](../gaps.md) G38).
- **No lock:** one atomic value. The switch does not wait for the engine, so a screen may call it.
- **The words** are `state::ABOUT_UNVERIFIED_TOO`, one text for beside the switch, with the three kinds of place in the index and without a
  number. The warning for one file is the owner's, word for word: `state::UNVERIFIED_WARNING`, its buttons `OPEN_UNVERIFIED` and `CANCEL`.
  A file that is `unchecked` does not open with the option either: for it there is `state::UNCHECKED_WARNING`, without the first button. That
  text is a session's; the owner has not seen it yet.
- **A mark in the damage test must be met.** In the encrypted image a node's own header does not tell its btree without the key, so the
  test found none to mark there, also in the older check of the disk's state, and nothing said so. Now the superblock's place of a
  btree's root tells it; no node to mark fails the test, each open prints what is marked, and the engine must have counted a wrong
  checksum, or none where nothing is marked. An extent gone or lost cannot be made in that image without the key: its cases are
  printed as 0.

## 2026-12-24: taken by session damage-d6 (plan-damage D6)

- **A rescue read is a call of its own,** `Volume::rescue_at`, with a list of gaps that the caller keeps for the file. `read_at` and the
  open go the way they went.
- **The smallest unit that can be lost alone** is what one checksum or one compression covers: our program gets such a part of a
  file whole or not at all, however little of it is asked for. In the test images that is up to 64 KiB of plain and 256 KiB of compressed data.
  Data with neither is lost block by block (512 bytes there). Data kept in the btree is lost as a whole.
- **Zeroes only for:** data that is wrong each time it is read (twice, as in D3) or marked as bad or lost by a writer; a bad sector; shared data that the
  file points to and that is not there; and what lies below a btree node that arrived wrong or is on a bad sector. **Everything else
  is an error,** also when a bad sector was met beside it, and then nothing is added to the gaps: a device that is gone, a timeout,
  a refusal, a pointer to a bucket used again since, a missing encryption key, an inode or a snapshot that cannot be read.
- **Two lists, *lost* and *unknown*.** Below a node that cannot be read there may be data or a hole; nobody can tell, so it is not
  counted as lost.
- **The btree is asked before the data,** so that shared data that is not there is never read: a read of it is a reason to repair for the
  engine, and we only look.
- **An extent that is gone without a trace** reads as zeroes like a hole. `Volume::missing` gives the difference of the sums for the
  whole file, a number without a place, and it can have space in it that was only set aside. It is not added to the gaps. None if it cannot be told.
- **A file that cannot be verified is read as it is,** no gap for that alone. The caller learns the kind from `Volume::doubt`, as at an open.
  A rescue does not refuse a disk of which an older state may be read (*unread*): whether to offer it is D8's.
- **The gaps are at most 16,384 ranges for each list,** joined where they touch; beyond that the count says "at least". A byte read twice counts
  once, so the count does not depend on how or how often an app reads.
- **Work for one call** is bounded by the length of the buffer, not by the file's size.
- **After the review:**
  - **A bad sector is read twice,** once more after it failed and not more often, whatever the length of the call: the USB source gives a medium
    error back at once, and one sector can cost 256 KiB. To keep to that each part of a file is read by itself, not a whole
    piece first; the engine reads the extents one by one anyway.
  - **An error of the device other than a bad sector is never a loss,** also when wrong bytes were seen in the same try: the bytes may be right on another
    copy, or the next time. A normal read still says *damaged* there, as D3 decided.
  - **Extents that a writer cut out of one share its checksum,** so one bad sector costs all of them: beside a hole put into an extent both
    ends are lost, two ranges. That is what the disk can tell, not a gap too many.
  - **Wrong data is read again by the rescue read too:** the engine does that itself only where a checksum says the data is wrong, not where only the
    decompression fails.
  - **The index is not read past the last key a call needs,** so a node that nobody needs cannot make a read fail.
  - **After a node that cannot be read** the next key counts from the node's end on. A key of the next node that begins before it stays *unknown* up to there:
    the engine looks for data in the node its place belongs to, so it could not be read.
  - **Shared data that a writer marked as not found is *unknown*,** and is not looked for. If it is there again, a read would make the engine
    take the mark away, a write; if it is not, that is the mark's word only.
- **The helpers that damage btree nodes in the damage test are a module now** (`tests/nodes`), used by the rescue test too.

## 2026-12-24: taken by session s3-fix (the review of S3)

- **Two forms of the report** (the manager's word): the default one leaves out what is on stderr, the messages of the engine and of the USB code,
  and says how many there were; the full one has them, with a warning at its head. They can hold names of files and small pieces of what is in
  them, and a filter by pattern would miss some. `api::report` takes which one; the debug APK's file is the full one.
- **The text of a panic is treated as one of the engine's:** it stays on stderr. In the app's own lines, the snapshot and the
  screen only that there was one and where in the code (the end of the path and the line). The error that is thrown to Java has the text as before.
- **Two rooms,** one for the app's lines and one for the engine's, 112 KiB each: however much the engine writes, the app's lines stay. A line counts
  with its time and its line break, so there is no bound of the number of lines beside it.
- **The whole text is at most 256 KiB,** in UTF-16 at most twice that: the rooms, 24 KiB of lines about disks, of which the rest is
  counted, and the head. Chosen, not measured.
- **A cut line says "at least",** as stderr comes in pieces of 4000 bytes and the piece does not know its line.
- **The build is "not known"** where git does not name the commit, and the commit alone is used, so a tag changes nothing.
- **An old `report.txt` is removed first,** so after a failure there is none.

## 2026-12-24: taken by session s3-log (plan-goal6 S3)

What the session after it (s3-fix, above) changed is marked.

- **The log is kept where all lines pass** (`tools/android-glue/src/kept.rs`): the newest 4000 lines, at most 256 KiB of text (now two rooms), a line at most
  1000 bytes. What is over is dropped, the oldest first, and counted; a cut line says so. 256 KiB
  is for the share sheet later, as Android limits what an intent carries. The numbers are chosen, not measured.
- **A line is one line:** control characters, line separators and bidirectional controls are U+FFFD, the rule for labels
  since d3-fix, now in one place. Lines from stderr begin with `stderr:` (in the report now `engine:`), so none of them looks like one of the app's. Logcat gets
  the text as before.
- **The lock is held only to add a line or to copy them,** and nothing under it writes to stderr: the thread that empties
  that pipe takes the lock too. Its order with the engine's locks does not matter, as no engine call is made with it.
- **File names stay out of the report, in debug builds too:** there logcat has them, the kept log has "an entry" (`log_apart`). The
  reason why a disk is gone is shown without a name for the same reason, on the screen as well.
- **The engine's lines are kept as they are** (now in the full report only) and can hold names, as the plan says (4.3): names cannot be removed reliably from free text, and
  without these lines the report says little. The report says so at its top.
- **The disk's label and UUID stay in,** as the plan has them among what the text can hold: with two sticks nothing else tells whose line it
  is. The report says that too.
- **Not in the report: the list of damaged files,** only its counts, and that they are only counts.
- **The build is named by the commit,** which `scripts/android-build.sh` hands to the compiler (`ABFS_BUILD`; "-dirty" with changes), and the
  engine by `UPSTREAM`. The version is the library's, as Rust does not know the APK's `versionName`.
- **Android's version and the model come from system properties** (`__system_property_get` of Android's libc), so no Java is needed.
- **How a test fetches it (Q4):** the log from logcat, as before; the full report, in debug builds, from `files/report.txt`,
  which every start of `DebugImageActivity` with an image writes anew. The image name `.` is refused before anything is opened, so
  it asks for the report alone. Release builds write no file.

## 2026-12-24: taken by session goal6-s2 (plan-goal6 S2)

- **Also named: BitLocker and LUKS.** A BitLocker stick has a boot sector much like FAT's, and an encrypted disk should not
  be called unknown if six or eight bytes tell.
- **Not named:** ISO 9660, UDF, plain HFS, ReFS, swap, LVM, RAID and others: "not known to this app". A stick written from an
  installer image mostly has a partition table too, and that is named. ext2, ext3 and ext4 get one name, as do FAT12, FAT16 and FAT32.
- **Several marks, several names,** where the bytes do not tell which is current (the rules: plan-goal6 4.2). No date or guess.
- **Two fixed reads,** 8 KiB at 0 and 512 bytes at 64 KiB. Checksums are not checked and places the disk names are not read, so the
  text says "looks like".
- **A disk with bcachefs's mark in the superblock or its layout** keeps the engine's error, but for a partition table newer than
  the only mark left (the manager's decision after the review, plan-goal6 4.2).
- **bcache is not told apart:** it has the same mark at the same place, so such a disk keeps the engine's error too.
- **The name is part of the error's message,** so it shows in the existing "Last failure" line and in the log; `state.rs` is unchanged.

## 2026-12-24: taken by session d4-fix (the review of D4, G38)

- **A disk's list goes by the superblock's internal UUID too** (the manager's word): the one the format makes and nobody changes, beside the
  UUID shown to the user and the sequence number. **Byte copies cannot be told apart:** a copy plugged in after the original
  goes on with its list, until one of the two is written to. Two of them are never open at once (one UUID, one open); if that
  changes, a list that is open is not given to a second disk.
- **An earlier state of a disk:** once the disk is seen with a higher sequence number, opened or not, its older list is shown as "an
  earlier state of this disk, it was written to since", with "Damage was known then." in place of "Copy your files first.": that is
  advice for the disk as it is now. The list stays readable under its number.
- **A disk that does not open again is told once,** as "cannot be opened", with what its list has; not as closed beside it.
- **Something the disk refers to and that is not there is a loss:** the root folder; an inode that an entry met since the open names (listed,
  or followed by a symlink); a subvolume that an entry of the folder being listed names. It is *damaged*, also when a
  node on the way failed its checksum, since the reference says that it was there (as in D2 for entries); *unread* once any read of the
  volume failed. The state of the disk follows. The error of that call is then `Damaged` or `Unread` with the same text, not `NotFound`.
- **An id that nothing refers to stays `NotFound` and is not listed,** also with a marked node on the way, where it counted as *damaged*
  before. **Not told apart:** a made-up id, one of a file deleted before, and one kept from an earlier open whose inode is lost, as long as
  no folder that names it was listed since this open. In doubt it is not listed: the listing of its folder does that. After a failed read
  such an open still says `Unread`, and is not listed either.
- **A symlink refused by its id before any listing is listed as itself, without a path,** as a regular file is. Nobody knows yet where it
  leads. If its folder is listed later and it is refused again, its target is a second entry.
- **More files than a list holds:** the text says "at least 1" for a kind that has none in the list. A count of the rest would need
  their inodes, which is what the bound is for.
- **An entry keeps the path it had** when a better one has no room.
- **File names do not go to the log in release builds:** an error carries its text twice where it has a name, once with "an entry" in
  its place. The calling app gets the first, the log of a release build the second, with the folder's inode. Debug
  builds, the debug APK among them, log the first. What a folder's mark says never has a name.
- **In the damage test each compared walk has a list of its own,** by a sequence number of its own in the superblock.

## 2026-12-24: taken by session damage-d4 (plan-damage D4)

- **A list belongs to a disk as one writer left it** (the internal UUID too since d4-fix, above): the UUID and the superblock's sequence number, which rises when somebody writes.
  The same disk plugged in again goes on with its list, so a loose cable does not begin the count anew. A disk written to since,
  for example repaired, gets a new list; the old one stays under its own number. A copy of the disk made byte by
  byte counts as the same disk.
- **Damage met before a replug is still said after it:** else the screen would say "no damage recorded" above "1 file damaged".
  `Disk::state` stays that of this open, `Disk::known` has both.
- **An entry has the kinds and causes of D2 and D3.** Counted apart: damaged, cannot be verified, and as a third number files that
  could not be read for a reason that is no damage (*not completely read*: a timeout, a bad sector, a failing device). Folders that
  miss entries are a fourth, as "3 files are damaged" is of files; they are counted whatever the reason.
- **A stick that is gone** lists only the files of which a read failed: they were open, so not completely read. An open or a
  listing refused because it is gone lists nothing, or a copy that goes on after the unplug would list every file. A read that fails
  only after the close is listed too.
- **One file is one entry by its subvolume and inode,** whatever name or handle it is met by; the first whole path stays, the worst kind
  stays. A symlink to a file is listed as its target, unless only the symlink is why it was refused. The same file in a snapshot is
  another entry: it is another file to the user, and may differ.
- **A file read well later stays in the list.** We do not see the end of a copy, so not whether the later one was whole.
- **Not listed:** what was only asked about (`api::doubt`), a folder that lists whole but whose names cannot be verified (D5 warns
  there), an id that is no file, a locked disk.
- **Bytes missing are never known yet.** A failed read says which piece was asked for, not what of it is lost, and the
  sector sums count whole blocks and can miss other damage. D6, which reads a file to its end, can count them.
- **Bounds of one list:** 100,000 entries, the last 25,000 only for damaged files and for folders; 4 MiB of paths, the last 1 MiB the
  same way; a path has at most 4096 bytes of names, its end kept. Without room for its path an entry is still counted and listed by its
  inode, so that the rescue reaches it. Beyond the entries the count says "at least". Kept of closed disks: 8 lists, an empty one goes
  first, then the one closed first, with a line in the log. The numbers are chosen, not measured.
- **The last look is between the engine's stop and its end** (`Volume::close`): its reads in the background are over then,
  and its counts can still be read. An error of the close itself is only logged.
- **The screen** gets one line for each disk with something in its list; a closed disk is shown only if it has such a line or damage.
- **No path and no name goes to the log** from the list.

## 2026-12-24: taken by session d3-fix (the review of D3 and S1, G38, G39)

- **Data is damaged only if it is wrong again when read again** (the manager's word). Our reader reads a piece whose data arrived
  wrong once more, whatever was read again below it, and the second answer counts: one rule for data with and without a
  checksum, and for a stick that goes in between. The price: damaged data is read twice as often.
- **Damage wins over a failing device only if both reads met wrong data.** So a stick that goes after one garbled read is *gone*.
- **The state follows each refusal** (`Sign::Refused`): whatever is refused as damaged, a file, a folder or an entry left out, makes
  the disk "damage found". The engine's counts of errors in file data alone no longer do; they are at most one line in the log.
- **A refused open is tried once more** if a btree node arrived wrong and no read failed, and is damage if it is refused again.
- **A folder whose btree node is wrong is *damaged*** if no read failed in that call and either the engine counted wrong bytes in it
  (another node than the one looked for: only if no read failed in the open), or no read had failed before (for a btree's root: none in the open). In doubt it stays *other*.
- **A failed read in a refused open** gives the disk the state *unread*, which such a disk does not show.
- **A timeout is told as one and the device not asked again,** also when it only left a file *unread*; in a listing it fails the listing.
- **`errors=fix_safe` at the open** (the manager's word): the option's default, so what most disks have.
- **In a label, control characters, line separators and bidirectional controls are shown as U+FFFD,** as bytes that are no text already are.
  File names are not changed: they are what an app asks for, each on a row of its own.

## 2026-12-24: taken by session d3-s1 (plan-goal6 S1)

- **One state for each disk, the worst that is true:** damage found, damage recorded, something unread, a check due, no damage
  recorded. "Not removed safely" is a note beside it. A check due comes last but one, as it can follow a version change.
- **What a disk says of itself is taken before the open and kept,** so a locked disk and one that cannot be opened have a state too.
  An open that fails because of damage is "damage found".
- **A disk that is gone or cannot be opened** shows no "no damage recorded" or "could not be read": both would say too much of it.
- **A disk not yet marked as in use** (`initialized` not set) has no note: nothing was written to it. Today's `format` marks
  its disks in use and shut down.
- **The snapshot is a copy made after each engine call,** so taking it waits for no open. Today's screen still does: `UsbVolumes`
  asks for the text on the worker thread that opens the disks, so "Opening ..." does not show there. The egui screen can.
- **The option `errors` is left as the disk has it,** for now ([gaps](../gaps.md) G39; replaced the same day by d3-fix, above).
- **Words:** for damage the screen says "Copy your files first." and no more (the owner's "rescue first"; shortened by him the same
  day).

## 2026-12-24: taken by session d3-s1 (plan-damage D3)

- **Four causes of a failed call, not the engine's errors by name** (`Cause`: damaged, medium, gone, other): what is done about
  them differs, the rest is in the message. An error that the code does not name is *other*: an error, never damage.
- **Damage wins, also over a stick that goes in the same call:** the bytes had arrived. The other way round, a gone
  stick is damage only if wrong bytes came from it twice (corrected 2026-12-24 by d3-fix, above).
- **A bad sector only if every failed read of the call says so:** a rescue may fill a bad sector with zeroes, and must
  not do that for a device that did not answer.
- **A bad sector keeps the kind `Io` across the boundary,** as the contract has no kind for it; Rust sees the cause beside it.
- **The probe after an IO error stays** (`Registry::on`): a device can go after the read that failed.
- **A row that fails because its data is damaged marks the folder *damaged*,** also once another read has failed.

## 2026-12-23: taken by session d2-fix (the review of D2, G38)

- **A symlink listed as a folder is a way to that folder,** as each folder entry is: the row carries the folder's id, so nothing
  tells by which name an app came. A bad symlink therefore holds back every file below the folder it was listed as.
- **A folder that misses entries is marked apart** (`Open::incomplete`): `doubt` of the folder says it, the files listed in it open.
  The mark is that of the last listing; before one, nothing is known. A listing fails only for the whole device: a kind that
  says so, or a read of the device's first bytes that fails after an entry was left out.
- **A row that fails is damage of the folder,** or *unread* once any read of the volume failed: its entry is there, so what it
  names is known to be missing. A symlink left out by the rules (dangling, absolute) is asked too, with the folder where its
  target was not found, and is no sign if nothing speaks against it.
- **A symlink's target shorter than its size is an error:** no target has a NUL.
- **A half-done insert or collapse of a range is *damaged*, not *unverified*:** every checksum fits, and it is known that the
  content is neither the old nor the new one (decision "two kinds of doubtful files"). As *unverified* the option "Open
  unverified files too" would give it out. An insert noted but not begun, and one whose last step is written, are whole
  and open; a collapse removes its range before it notes that it began, so it counts from its start.
- **A noted truncate excuses only data past exactly the size it sets.** The size is set first, so the bytes up to it are right.
- **In doubt of the list of these operations a file is *unverified* at most:** the list is no part of the file.
- **An open file is judged again after a read, when the engine met an error since,** before the bytes are given out: only its inode
  and data, not its names, which decided the file at the open. Errors in file data do not count, or a file with a second
  copy, repaired at every read, would be judged at every read. While it is in doubt each read judges again and is refused.
- **An entry is compared with the one its file remembers** (`bi_dir`, `bi_dir_offset`), by the rule of the engine's own lookup:
  a file with several names may remember another one, if that is there and leads to it; none remembered is no sign; the
  roots of subvolumes are left out.
- **Kept, as it raised no false alarm:** none on the images at hand, after random links, renames, overwrites, exchanges, unlinks
  and snapshots by the engine, closed or copied in the middle.
- **`tools/fs-read` looks inodes up without the key cache,** in the btree and the journal's keys.
- **The damage test writes to copies of its own image files** with the engine, stopped by the engine's own test knob: nothing else
  makes a half-done operation. The app opens nothing that way.

## 2026-12-23: taken by session damage-d2 (plan-damage D2, G38)

- **Nodes that count as "on the way" to a file:** the subvolume's key; all of the snapshots btree, which decides the version of a key
  that is seen; the inode; every extents node of the inode, inner ones too; the reflink nodes it points to; and for each folder
  entry it was listed as, the entry and the folder's inode, up to the root, since a wrong entry puts another file under a trusted
  name. For a symlink also its target and the links passed. Of a folder above only the entry counts, not its other names.
- **Not counted:** alloc, backpointers, lru, accounting, quotas, xattrs, stripes: a read does not take its bytes from them.
- **The nodes are walked at each question** and read again if they left the cache, so the answer does not depend on it.
  Nothing is remembered between questions.
- **The journal counts for the whole disk:** an entry used with a wrong checksum, or missing ones, make every file
  *unverified*; a failed read of the journal makes every file *unread*, as an older state may be shown.
- **Damage only recorded on the disk earlier holds nothing back:** each file is judged by what is there now.
- **A failed read is remembered by its place.** An unreadable node is *unread* only if a read failed there, else *damaged*. Other
  engine errors are *unread* once any read failed: in doubt not "damaged".
- **An id with no such inode is an error, not damage:** another app may hold the id of a file deleted since.
- **Sector sum and end of file as the engine counts them** (`posix/check_extents.rs`), so space reserved past the end is no damage.

## 2026-12-23: taken by session journal-torn (engine patch 0021, G38)

- **`read_entire_journal` stays as it is** beside the patch: one image made by hand, `clean-bit-cleared`, needs it. Narrower is
  possible, only when the superblock lists no journal (`has_journal()`): not tried.

## 2026-12-23: taken by session damage-d1 (plan-damage D1)

- **`read_entire_journal` only for a filesystem not shut down, and only up to 64 MiB of journal.** The option makes the engine
  keep every entry it finds, and skip its fast search of large journals. 1/128 of a 128 GiB stick is 1 GiB, more than an
  app may use. The limit is a guess on the safe side, no measurement. A clean disk needs no journal.
- **Not a second open after a refusal:** it would cost nothing on whole journals, but meets the same memory on a large one,
  and has to guess from an error what went wrong.
- **The unclean test image is killed later** (`file-09000`, was `file-01000`): an early kill can leave only the first
  flush, and without it there is no filesystem. The damage test now needs two.
- **The test's cases of a sound disk with failed reads gain the journal's newest flush:** the older cases alone no longer tried the rule.

## 2026-12-23: taken by session e3-fix (the review of the damage detector, G38)

- **`Damage::state()` with three values replaces `is_damaged()`:** nothing met, unread, damaged. A yes or no hid that
  answers can be incomplete after a failed read. For rule R1 a caller asks for
  "nothing met"; the words differ, since an unread disk may be sound.
- **Failed reads are noted at the block source,** where each one passes. Any failed read counts, also one that only made its own call fail: which answers it touched is not
  known. The price: one bad sector in one file puts the whole disk in "unread" until it is closed.
- **A list of names, not prefixes, says which errors are damage after a failed read,** and a test holds the number of
  the engine's kinds: a moved pin with a new kind fails until it is decided. This replaces the prefixes of
  2026-12-22. When in doubt a kind is "unread", never "nothing".
- **The error counts are read only when the engine threw an error since** (`error_throw`), as their text grows with the
  kinds of error met. The btrees' and the filesystem's flags and the failed reads are looked at every time.
- **The counts are not compared with the superblock's any more:** they start at none at the open, so with the comparison
  we missed a new error of a kind in the disk's history. This replaces the comparison of
  2026-12-22. The test runs on a disk with a history of every kind: a pin that loads them fails there.
- **The test judges each answer when it is given,** by the state at that moment; it no longer counts another failed call,
  or damage known later, as an excuse.

## 2026-12-22: taken by session engine-tests, second part

- **The gate also names the 17 tests of patches 0006 and 0007** (the manager's word), so 28 in all; this replaces "only
  the tests of patches 0011 to 0019" below. They need no build of their own: the kernel crate's tests are one program.

## 2026-12-22: taken by session cloud-setup

- **`scripts/cloud-setup.sh` starts only with `--cloud-computer`, on Ubuntu 24.04 x86_64, as root.** The option stops a
  start by accident, the other three stop most wrong machines: the owner's computer fails two of them. The release
  is exact because the script builds libblkid only for want of a new one in 24.04.
- **It is the one script that writes outside the repository and `/var/tmp/abfs`** (code-quality rule 7): packages by
  apt, Rust by rustup. That is its job, on a machine made to be wiped.

## 2026-12-22: taken by session engine-tests

- **The gate names each of the 11 tests** (`scripts/engine-tests.sh`) and compares the number that passed with
  the number named. A cargo filter that matches nothing passes, and a list read from `patches/` would shrink
  with a dropped patch without a word. The price: a new engine patch adds its test's name by hand.
- **Only the tests of patches 0011 to 0019,** as the brief says. The tests of our block-source patches (0006 to 0009)
  still run in no gate; adding them is a line each in the same script.
- **In hosted CI it is a step of the host job,** which has the engine's packages and cache and a libblkid new
  enough for the tests' format.

## 2026-12-22: taken by session damage-state

- **The engine's error counts are the main source of the damage state** (`tools/fs-read/src/damage.rs`,
  G38), compared with the superblock as read before the open. They never shrink. The only public reader is `Fs::errors_to_text`, so its text is parsed, by
  name; the alternative, `SbFieldOps::from_cpu`, changes the superblock in memory.
- **The device's checksum counter is not used**, though it counts bad nodes too: a torn journal entry,
  normal after an unplug, adds to it as well. The device's read counter is used only to tell a cable
  from damage.
- **Two error names are left out**: `compression_type_not_marked_in_sb` and
  `compression_opt_not_marked_in_sb`. The superblock does not name a compression in use; no data is
  wrong. The test makes such an image by taking zstd out of a superblock. For the same reason neither the flag `errors_fixed` nor
  `shutdown_with_errors_fixed` at close is a sign: that image ends with it.
- **After a failed device read, a sign is `Unread`, not damage**, unless only bytes that did arrive can
  cause it (a bad checksum, a bad key). A real damage may so be called `Unread` until it is met again
  after a replug; the other way round a loose cable would be called a damaged disk.
- **The test puts its flips over the image in memory** instead of copying it, and runs each group of
  cases in a child process, which a time limit can end. Two flips in each of two late nodes per btree
  of the many image, not more: each such case is a walk of 10 000 files, about 2 s.
- **An unclean image is a format killed partway** (`make-test-image.sh --kind unclean`), so its content
  differs on each run: the test asks only for no error, no damage and no wrong byte. Clearing the clean
  flag of a closed image does not make one.

## 2026-12-22: taken by session engine-fixes

- **winbcachefs' patches 0004 to 0012 are taken as they are**, as 0011 to 0019: diff, author, date and
  message text. Only the `Assisted-by` lines of AGENTS.md section 4 are added, naming the models that
  winbcachefs' own commits name. The change of 0011 is not Windows-specific.
- **Patch 0011 has no permanent test:** it would need an allocator of its own and a way to make an unclean image in `tools/`.
- **No new gate for the engine's own tests**: `scripts/ci.sh` is unchanged; the command is in works.md.

## 2026-12-21: taken by session sh-double-bracket

- **The 2026-12-20 note that shell:S7688 is kept off is superseded** (decision 2026-12-21, `[[ ]]`
  in the scripts): the scripts now test with `[[ ]]` and the suppression is gone.
- **shellcheck enforces it**: `scripts/lint.sh` runs shellcheck with its optional
  `require-double-brackets` (SC2292), so a new `[ ]` fails the lint gate here before SonarCloud
  sees it; code-quality rule 7 says so. It flagged 166 tests before the conversion and none after.
- **A mechanical conversion, no other change**: `[ x ]` became `[[ x ]]` with the quoting kept;
  every `=` compares against a quoted value or a plain word without glob characters, so `[[ ]]`'s
  pattern matching changes no result.

## 2026-12-21: taken by session g5-fix-g33

- **The symlinks to directories are in a new image kind, `links`, not in the smoke tree**: the
  smoke tree is also the usb-stick tree (the owner's stick, docs/usb-stick.md) and the tablet's
  image root, whose checks (`provider_view`, `ProviderCheck`) do not expand a symlink to a
  directory; changing it would break the owner's stick run and touch the Java. The `links` kind is
  the smoke tree plus `links/`, read by host-smoke's walk and the app's image test.
- **A symlink to a regular file keeps its own id** (owner Q2 = a names directories only): its
  open already follows the link, and its row stays below the link's directory as before.

## 2026-12-21: taken by session g5-fix-replug

- **A stale handle is `Gone`, an unknown one `NotFound`** (owner Q1 = b): a handle stays in the
  registry until `release`, not dropped when its volume closes, so a read after the unplug says the
  volume was closed ("open the document again") rather than "not open". Both reach the reading app
  as EIO. A volume open carries a process-wide serial that is never reused, so the same UUID opened
  again is another open.
- **`Provider.open` returns `long[]` `{handle, size}`**: one call, no Java class for the pair; a
  handle that cannot reach Java (array allocation fails) is released in Rust, and Java releases it
  when `openProxyFileDescriptor` throws. `Provider.release` throws nothing (`onRelease` may not).

## 2026-12-21: taken by session g5-fix-errno-jni

- **The kind of a bad Java string depends on where it comes from** (review-goal5 finding 12): a
  document id (from the client's URI) stays `NotFound`, so the provider still answers
  `FileNotFoundException` as before; the app's own Java arguments (USB device name, root id, files
  directory, image name) are `Internal`, as our Java never passes null; the mode and a projection
  column (the client's) are `Unsupported`, a request this version does not take.
- **A failed throw is logged, not matched** (finding 11): clippy refuses a `match` with two empty
  arms, so an `if let Err(Pending)` with the reason in a comment, which also leaves a line in
  logcat.

## 2026-12-21: taken by session g5-fix-usb

- **A device of more than one configuration is refused in `find_bot`** (review-goal5 finding 5,
  the brief's default), not in `Usbfs::open`: the descriptors are where the count is, the check is
  pure and tested there, and the walk over several configurations goes. This replaces the
  2026-12-19 g5-s4-usbfs line "the active configuration is not checked". `DescriptorError::
  Configurations` reaches the app as `OpenError::Interface`, kind `Unsupported`.
- **A deferred sense is acted on as this command's** (finding 19), as before: for a read-only
  disk a deferred error can only be about an earlier read, which failed or will be retried the
  same way. Only the log says "deferred" (`Sense`'s `Display`); `IoCause` is the engine's and
  carries no such field.

## 2026-12-21: taken by session g5-fix-fs-read

- **The key-in-the-clear test image is a by-product of `--kind encrypted`**, `clear-key.img`
  beside `encrypted.img`: the copy made before `set-passphrase`, the same tree and manifest. No
  new kind and no second format run; `host-smoke.sh` already makes that kind.
- **Every step of an open leaves its outcome in the status's "Last failure"** (review-goal5
  finding 10), not only the last step: a successful early step clears an old failure and a later
  failure sets it again, so the open's last step decides.
- **fs-read's one unit test that calls `init` unregisters its thread from RCU** with a drop guard
  (as upstream's `fusemount.rs`), not by moving the test into a `harness = false` binary: one
  line of set-up, and the guard also runs on a panic.

## 2026-12-20: taken by session g5-s10-cleanup

- **`--proto '=https'` in lib.sh `fetch` too**, not only in keyutils-check.sh (the one SonarCloud
  flagged, shell:S6506): the same `curl -L`, and every URL the scripts fetch is already https.
- **Two suppression reasons corrected** from the brief's wording, the suppressions kept as approved:
  the scripts are bash, not POSIX `#!/bin/sh` (shell:S7688 is kept off as a style preference: they
  use `[ ]`, shellcheck-clean); `third_party/linux-keyutils` is a path dependency of
  `bcachefs-tools/` and `tools/`, not a member of a root workspace (there is none).

## 2026-12-20: taken by session g9-ci-sonarcloud

- **Engine jobs on `ubuntu-26.04`**, the others on 24.04 (as winbcachefs): host-smoke's test images
  need upstream's `format`, which refuses 24.04's libblkid 2.39.3. `.github/actionlint.yaml` names
  the label, which actionlint 1.7.12 does not know.
- **No build cache for the target trees:** the scripts build into `$ABFS/target`, outside every
  workspace, and the engine's release trees for host and Android would outgrow GitHub's cache;
  rust-cache keeps only the registry and git checkouts. The pinned downloads are not cached either.
- **android-check runs in `build.yml`**, before android-build, not in `ci.yml`: both need the NDK.
- **SonarCloud runs whenever `SONAR_TOKEN` is set:** winbcachefs also waits for a repository
  variable `SONAR_CI_ANALYSIS`; the owner already turned Automatic Analysis off here.
- **`scripts/sonar-reports.sh` makes the reports**, so the exact commands run locally and pass
  shellcheck; it prefixes `tools/` to clippy's paths, which cargo gives relative to the workspace.
  `third_party/**` is excluded from SonarCloud as well (a vendored crate, held to the published one
  by keyutils-check.sh).
- **Advisories ignored by id** (G34) rather than a lock patch: `patches/` was out of this brief.
- **No Dependabot:** a cargo update of `tools/Cargo.lock` alone fails tools-sync.sh.

## 2026-12-20: taken by session g5-s8-provider

- **The debug-only call is kept out of release builds twice:** its Rust export behind the cargo
  feature `debug-image` (android-build.sh builds `libabfs_app.so` once with, once without, and
  copies each out: the two builds write the same file), its Java class in `src/debug`. It returns
  text, as the smoke app's calls do (the screen shows it), and opens a plain file name only.
- **The image activity is exported with `android:permission="android.permission.DUMP"`** so that
  `adb shell am start` may start it and apps may not (the shell holds DUMP; not measured on the
  tablet). An activity started from `MainActivity` by an intent extra was the alternative: it would
  put debug logic into the release class.
- **`tools/app` is one Gradle project** (no `:app` subproject), its lockfiles and verification
  metadata written by `--write-locks` and compared with the smoke project's (equal but for two
  Gradle metadata files).
- **One worker thread (`UsbVolumes`) runs every native call but the provider's**, for the process:
  opens, closes, the status text, the image open; a configuration change only reads the status
  again (G21). Java asks permission for any device with a class-8 interface and lets Rust refuse
  other subclasses and protocols, so the refusal reaches the status text (rule 8).
- **The permission answer and `USB_DEVICE_DETACHED` share one runtime receiver**, registered once
  on the application context, `RECEIVER_NOT_EXPORTED` from API 33 (as the smoke app's, which worked
  on the tablet); lint's `UnspecifiedRegisterReceiverFlag` is suppressed on the branch below API 33
  only. That a not-exported receiver gets the detach broadcast is not measured (S9 measures the
  root gone after unplug).
- **The provider overrides every writing method** to throw `UnsupportedOperationException` (short
  messages in Java) rather than rely on the base class, whose code the SDK's stub jar does not hold.
- **Android lint is part of android-build.sh**, not a new gate: it runs after the build with Gradle
  `--offline`, every warning an error; `ChromeOsAbiSupport` is off (arm64 only). It made the
  manifest add `dataExtractionRules` (nothing backed up) and `fullBackupContent="false"`.
- **The release APK is unsigned and not shrunk:** built and checked only; nothing is distributed.

## 2026-12-20: taken by session g5-s7-app-core

- **android-glue's `run` takes any closure** and answers on the one engine thread, jobs in order,
  with the smoke library's 600 s reply timeout for both libraries; `start(tag)` names the
  library in logcat (the first tag stays) and starts the stderr pump. A late answer is logged
  without the job's name (the generic job has none).
- **The app's registry is a `thread_local` of the engine thread**: `Volume` never leaves it; each
  call of `abfs_app::api` is one job. A failed open is kept for the status text.
- **Names come from listings:** `document(id)` knows an inode's name and directory only from a
  `children` (or symlink lookup) since the open; an id not listed since then is `NotFound`. A URI
  kept by another app across a re-plug works again once its directory is listed. The engine's
  inode backpointers (`bi_dir`) are not used: a hard link has more than one name.
- **A symlink's document id is the link's own inode;** its row has the target's kind, size and
  mtime under the link's name (MIME from that name); reads go to the target. Each link is resolved
  once per open and cached. `..` follows the directory a name was listed in; unknown, or above the
  root, is left out. Non-UTF-8 names are shown with U+FFFD.
- **Gone after a failure:** the engine's reads report text, not the source's errno, so after an
  `Io` or `Timeout` the registry reads 512 bytes at 0 from the source: `Gone` (sticky in every
  source) marks the volume gone, its root unlisted, its documents `Gone`.
- **An encrypted filesystem** is registered locked from its superblock (`fs_read::read_super`),
  never opened: its root row says "locked", it has no children, any other document is
  `KeyNeeded`. A second open of an open UUID is refused (`Unsupported`).
- **Rust builds the `MatrixCursor`** through JNI (constructor and `addRow`, `Long.valueOf`), so a
  provider method is one call (code-quality rule 8). The natives sit on the classes E8 accepted
  (`UsbVolumes`, `MainActivity`, `Provider`), `static native`; no new Java class. `UsbVolumes`'
  calls throw `IOException` (E2 lists the provider's entries only). Root rows have no icon
  (a resource id only Java knows; S8). Column names, flags, `MIME_TYPE_DIR` and the signatures of
  `MatrixCursor(String[])`, `addRow(Object[])` and `ErrnoException(String, int)` were checked with
  `javap` against the SDK's android-36 `android.jar`; `EIO` is Linux's 5 (`OsConstants.EIO` is
  not a compile-time constant).
- **`libabfs_app.so` is built and checked by android-build.sh** (exports, needed libraries) but
  not packed: the app's APK comes with S8. `scripts/licences.sh` still reports the smoke
  library's crates; the app library's dependencies are the same crates (no new crate in the lock).

## 2026-12-20: taken by session g5-s6-fs-read

- **fs-read's image tests run on `main`, and only with `--ignored`:** `tools/fs-read/tests/image.rs`
  is a test binary without the test harness, as libtest's threads would exit registered with RCU
  (pitfalls). It needs the smoke image and the tree it was made from, so plain `cargo test` prints
  that it is ignored; `scripts/host-smoke.sh` makes the image and runs it with `--ignored`
  (`ABFS_FS_READ_IMAGES`), as `scripts/android-build.sh` runs block-source's ignored NDK check.
- **mtime by the engine's own conversion:** `Fs::time_to_timespec` (the superblock's time base and
  precision), what the engine's VFS layer gives `st_mtime`; the image tests compare it with the
  source tree's mtime to the nanosecond, for files and symlinks. Directories are compared by kind
  only: `format` makes `lost+found` itself (mode 0700).
- **The UUID is the user UUID** (`SbHead::uuid`, what `--uuid` sets and `show-super` prints), and
  the label the superblock's bytes up to the first NUL; both read once at `Volume::new`.
- **`read_dir` collects, sorted by name**, and looks each name up (the `SubvolInum`, crossing into
  subvolumes), as smoke-walk did; the plan's "streams dirents" is left for when a directory too
  large to hold its names shows up.
- **`read_at` copies through the volume's one 1 MiB engine buffer**: any offset and length, read as
  whole blocks of at most `MAX_IO_SIZE`. smoke-walk's walk keeps a second 1 MiB buffer of its own,
  so a walk holds 2 MiB (was 1), still independent of file sizes.
- **`fs_read::Error`** carries what failed and the engine's `BchError` when there is one, for S7's
  error kinds; smoke-walk turns it into its string errors, prefixed with the entry's path. The open
  errors keep their text (`opening NAME: ...`).
- **`init` moved to fs-read too**, re-exported by smoke-walk, so host-smoke and android-smoke are
  unchanged; S7 moves the engine thread into android-glue.

## 2026-12-20: taken by sessions g5-s5a-usb-tablet and g5-s5b-usbfs-fix

- **usbfs bulk transfers in pieces of at most 16 KiB** (`MAX_BULK_BYTES`): usbfs refuses a
  `USBDEVFS_BULK` buffer over `MAX_USBFS_BUFFER_SIZE` (16384, `drivers/usb/core/devio.c`) with
  `ENOMEM`, which the first tablet run hit on a 120 KiB READ(10). A transfer is split in
  `Usbfs::bulk`, not in the BOT layer: the 240-sector transfer limit stays one SCSI command, and
  the sim, which has no such cap, is unchanged. A short piece ends the transfer (the device sent
  less); all pieces share the one timeout, and a transfer whose budget is spent between pieces is a
  `Timeout`. 16384 is a multiple of every bulk packet size (64, 512, 1024), so only the last piece
  can be short. Asynchronous URBs (`USBDEVFS_SUBMITURB`) would avoid the cap but are not in the
  plan's ioctl list (1.4).
- **No descriptor check for a USB source:** smoke-walk's `read_source` takes `Option<identity>`;
  `None` skips the `/proc/self/fdinfo` check, as the usbfs fd is open for writing (usbfs needs it).
  The USB source's guard is the command allow-list and the engine's write counter (block-source
  *Read-only* layer 5 needs a USB sentence: HANDOFF, for the manager).
- **The walks loop:** the smoke app's USB mode walks the stick `walks` times (default 1) with one
  open, each walk logged with its time; the first failure ends it as `engine: walk K of N, failed
  after T s`. The unplug phase starts 1000 walks, so the stick is still being read when the owner
  pulls it.
- **`usbNotOpened`:** when Java opens no device (none or two found, permission refused,
  `openDevice` null), it calls this one function and Rust writes `result.error`, so every
  outcome is a result file written by Rust, as in the image mode.
- **Java's device filter:** an attached device with an interface of class 8 (mass storage),
  subclass 6 (SCSI transparent), protocol 0x50 (Bulk-Only); exactly one must be attached. Rust
  finds the interface and endpoints itself (E2 (b)).
- **Receiver flags:** the permission answer's receiver is registered `RECEIVER_NOT_EXPORTED` from
  API 33 (required from API 34); its `PendingIntent` is `FLAG_MUTABLE` (the system adds the
  answer) and explicit (`setPackage`), as Android 14 asks of a mutable one.

## 2026-12-19: taken by session g5-s4-usbfs

- **The ABI check** is a host test of `tools/block-source` (`usb_usbfs_abi_ndk_header`) that
  writes `_Static_assert`s from our Rust values (opcodes, `size_of`, `offset_of!`) and compiles
  them with the NDK's aarch64 compiler (`-fsyntax-only`); a deliberately wrong assert must fail,
  so the check cannot pass without being evaluated. It is `#[ignore]` with its reason (it needs
  the NDK's environment) and `scripts/android-build.sh` runs it and fails unless exactly one test
  passed. The Rust layouts are the host's (x86_64); both targets are LP64 with the same ioctl
  encoding in rustix, so they equal aarch64's.
- **Our own `Ioctl` impl** (`Request`): rustix's `Updater` drops the syscall's return value, which
  is the byte count of `USBDEVFS_BULK` and `USBDEVFS_CONTROL`.
- **Errno kinds:** `ENODEV` and `ESHUTDOWN` are `Gone` (usbfs on a disconnected device, and a
  transfer cut off by it); `EACCES` and `EPERM` `Refused`; the rest `Os`. What the tablet gives on
  an unplug is S5's measurement (G24).
- **Timeouts** are rounded to milliseconds and never 0: usbfs waits forever on 0.
- **Descriptors** are read with `pread` from offset 0: the fd is shared with Android's
  `UsbDeviceConnection`, whose native side may have read it; the caller's offset is left as it was.
- **Alternate settings:** a BOT interface found only at an alternate setting other than 0 is
  refused (`OpenError::AltSetting`): selecting it needs `USBDEVFS_SETINTERFACE`, not one of the
  plan's ioctls (1.4). The active configuration is not checked: a claim of an interface that is
  not in it fails with the kernel's errno, reported as `OpenError::Claim`.
- **The kernel driver is not rebound** on drop (no `USBDEVFS_CONNECT`): the plan's list of ioctls
  has none, and a rebound usb-storage would give the disk back to the system (vold, G30); not
  measured.
- The test helpers `Scratch` (file tests) and `stick()` (descriptor tests) became `pub(crate)`
  for the usbfs tests instead of being copied.

## 2026-12-19: taken by session g5-s3-sim-smoke

- The Linux constants of g5-s2-bot below stay **unverified**: no kernel tree is in the container
  (searched for `scsiglue.c`, `sd.h`, `transport.c`; none under `/usr/src`; the NDK sysroot has
  uapi headers only) and the brief allowed offline sources only. 240 sectors, 30 s, 5 retries,
  10 s and 5 s remain recalled values; a session with a kernel tree should read them.
- The harness's USB mode is options of `tools/host-smoke` (`--usb BS`, `--usb-gone-after N`,
  `--usb-recover`), not a second binary: one walk, one copy-out, one manifest code path for every
  source. The recovery schedule is fixed in the harness (`usb::RECOVER`, READ(10)s 3-21, early so
  every image's walk meets it) and the run fails if a fault never fired.
- The allow-list check in host-smoke.sh compares the opcodes the simulated device logged with a
  list written out in the script, not with block-source's enum, so a command added to the enum
  without the script fails the gate.
- Gone mid-walk and the recovery walk run on the smoke image at 512 only; every kind runs clean at
  512 and 4096. The faults are in the transport below `Aligned`, so block size does not change
  what they test.
- The stick's tree is a new image kind, `usb-stick`: the smoke tree and `large-128m.bin` (128 MiB
  and 4097 bytes, SHAKE-256 like the others) in a 256 MiB image, read by host-smoke like the other
  kinds, so the tree the owner formats onto the stick is proved readable through the sim first.
  Label `abfs-usb-stick` (`abfs-$KIND`, as every kind).
- block-source.md *Checks* (plan S3 asks for a factual line) is not edited: the brief forbids
  touching `docs/contracts/`; the proposed text is in HANDOFF for the manager.

## 2026-12-19: taken by sessions g5-s2-bot and g5-s2b-bot

- The constants follow Linux, recalled, not re-read from a kernel tree (no tree local, web access
  refused): the transfer limit `TRANSFER_LIMIT_BYTES` 240 sectors of 512 bytes (usb-storage's
  `max_sectors` below SuperSpeed, `drivers/usb/storage/scsiglue.c`); 30 s per bulk transfer
  (`SD_TIMEOUT`, `drivers/scsi/sd.h`); GET MAX LUN 10 s and the BOT reset 5 s
  (`drivers/usb/storage/transport.c`); `SENSE_RETRIES` 5 (`SD_MAX_RETRIES`); TEST UNIT READY at
  open up to `READY_RETRIES` 30 more times, 1 s apart for a unit becoming ready (sd's spin-up
  pause), about one command timeout in all. Reason: Linux reads these sticks every day; one
  `Timing` value (`Timing::LINUX`) so the tests run without the pauses.
- The `UsbDisk` tests live in `tools/usb-sim`, not in block-source's unit tests (plan-goal5 section
  7 expected both): a dev-dependency of block-source on usb-sim would build a second copy of
  block-source inside its own tests, whose types are not the ones under test.
- A UNIT ATTENTION 0x28 (medium may have changed) before the open completes is sent again like any
  other unit attention: nothing was read yet, so no read can be from another medium. After the
  open it is `Gone`, sticky.
- GET MAX LUN: a stall, no data, a byte above 15, a timeout or another transfer error is LUN 0
  (said once in the log), as usb-storage does; only `Gone` and `Refused` fail the open.
- The CSW's residue is checked (not above the length asked) but the bytes that count are those
  the data stage delivered: fewer is `Io(Short)` whatever the residue says, a residue that lies
  about bytes that all came is ignored.
- After a second failed exchange the reset recovery is done once more before the error is
  returned, so the next command starts on a device in a known state; the error itself is not
  sticky. A failed reset recovery is sticky `Io` with the transfer's errno.

## 2026-12-19: taken by session g5-s1-scsi

- `Command::read` builds READ(10) when the start and the last LBA fit 32 bits and the count 16
  bits, READ(16) otherwise; a read of no blocks or past LBA 2^64 - 1 is an error. Reason: READ(10)
  is what every stick takes; READ(16) only where (10) cannot address.
- A CSW with status 2 (phase error) is returned without a residue check: BOT 6.3 calls it
  meaningful whatever the residue, and the caller does reset recovery anyway.
- Sense data in descriptor format (0x72, 0x73) is parsed though fixed format is asked: a device
  that sends it still names key, ASC and ASCQ, and refusing it would hide them.
- INQUIRY's vendor, product and revision are made printable ASCII (`?` for anything else) and
  trimmed: they go to logs, and the device's bytes are input.
- `Command::decode` and `Cbw::decode` are in the codec, for the simulator of S2 and its CDB log:
  they refuse any opcode off the allow-list and any CDB that `cdb()` would not build byte for byte.
- Capacity checks reuse the engine's `check_geometry` (one place); `blocks * block size` overflow
  is `CodecError::CapacityOverflow` with the device's last LBA. A power-of-two block size above
  the transfer limit is left to `Aligned::new` (S2), which refuses a limit of 0 blocks.

## 2026-12-19: taken by session goal4-fix-j

- A bad geometry is `SourceError::Geometry { size, block_size }` (errno `EINVAL`, text "bad
  geometry: 0 bytes in blocks of 512"), not `OutOfRange`: this revises the 2026-12-17 "no new
  error kind" below (review finding 44: an empty image read as "read of 512 bytes at 0 is outside
  the source's 0 bytes"). `blocks * block size` overflowing reports `size` as `u64::MAX`; a
  transfer limit of 0 is `Geometry` too, with the real size and block size.
- Patch 0009 tests `empty_preflush` as a local in `submit`, its only caller (finding 46). The
  comment pass of finding 43 also dropped the doc comments on `IoCause` and `Submitted::Failed`,
  which restated their names; `fd()`'s, `read_super_dev()`'s and the like stay (they say when
  or what for).

## 2026-12-19: taken by session goal4-fix-g

- The apps' minSdk (`ANDROID_MIN_SDK`) is set in `scripts/android-ndk.sh` and reaches the other
  scripts through `env.sh`; the SDK platform and build-tools (`ANDROID_COMPILE_SDK`,
  `ANDROID_BUILD_TOOLS`) in `scripts/android-toolchain.sh`, next to their zips' sha256. The NDK's
  compiler is chosen by the minSdk and `android-ndk.sh` runs (ci.sh, android-check.sh) without
  sourcing `android-toolchain.sh`, which downloads the JDK, Gradle and the SDK. targetSdk is the
  compileSdk, so one variable holds both. Gradle gets them as `-Pabfs*` properties rather than by
  a check that compares copies: there are no copies.

## 2026-12-19: taken by session goal4-fix-i

- `tools/rustfmt.toml` keeps rustfmt's defaults (`max_width` 100) and sets only stable options:
  `edition` and `style_edition` 2024 (the crates' edition, so a bare `rustfmt file.rs` formats as
  `cargo fmt` does) and `newline_style = "Unix"` (as upstream). Upstream's other two settings
  (`enum_discrim_align_threshold`, `struct_field_align_threshold`) are unstable options that the
  stable toolchain ignores with a warning, and upstream's own tree is not rustfmt-clean
  (review-goal4 finding 42), so there is no upstream layout to copy. `cargo fmt` formats only the
  workspace members, never the path dependency in `bcachefs-tools/`.

## 2026-12-19: taken by session drop-kotlin

- AGP 9.5.3 asks for the Kotlin Gradle plugin 2.2.10 on its own classpath (its POM), even with no
  Kotlin to build. Removing the `org.jetbrains.kotlin.android` plugin alone would have resolved
  2.2.10, a new artifact; a `classpath` constraint in `tools/android-smoke/build.gradle.kts` holds
  it at the 2.5.0 already locked and verified, and `android.builtInKotlin=false` keeps Kotlin out
  of the app module. The lockfile rewrite (offline) only dropped entries.
- Rust opens `smoke.img` with std (`O_RDONLY`) and still hands the engine the descriptor through
  `FileSource::from_fd` (D7), so the Android path S4 built is the one the tablet run would prove.
- The Java glue catches nothing. A library that does not load (the one failure Rust cannot report)
  crashes the app; `scripts/android-smoke.sh` already reports a crash from the crash buffer. Before,
  Kotlin wrote it to `result.error`; keeping that would have put a second writer of the result file
  in Java.
- `runSmoke` returns a Java `String` built with `NewString` from UTF-16 (the manifest decoded as
  UTF-8, lossily, as Kotlin's `String(bytes, UTF_8)` did); the file gets the exact bytes.
- `EngineException` and `readTree(fd)` are gone: nothing throws or calls them.

## 2026-12-18: taken by session g10-s4

- The Android smoke test's `read_image(fd)` names its source `fd:N` (the label in the engine's
  errors and in the descriptor check), and the `OpenError` becomes the call's error message as
  host-smoke does (`to_string`). Since S4 nothing opens by path on Android: the g10-s3 entry's
  "the by-path open the Android smoke test still uses until S4" no longer holds; `read_image(path)`
  in smoke-walk is now used only by host-smoke's `--by-path` comparison.

## 2026-12-18: taken by session g10-flush

- Since 0009 the engine's flush (an empty `REQ_PREFLUSH` write) is done silently, like a
  `REQ_OP_FLUSH`: it is not said, so the "op N refused" line of g10-s3 below now catches only
  writes with data, empty writes without `REQ_PREFLUSH`, discards and other ops. No counter added.
- The rule is `REQ_OP_WRITE`, `REQ_PREFLUSH` set, `bi_size` 0, other flags ignored: the engine's
  two flush forms (`write_preflush` with `REQ_SYNC|REQ_IDLE|REQ_META`, `dev_flush` bare) both match.

## 2026-12-18: taken by session g10-s3

- The plan's `DevRef` is named `DevSpec` (`fs/sb/io.rs`): `fs::DevRef` (`sb/members.rs`,
  re-exported by `fs/fs.rs`) is already a device reference, and `fs.rs` needs both.
- 0008 adds `read_super_dev_to` beside `read_super_dev`: `claim_to` calls the `_to` form, as it
  called `read_super_to`. `read_super_silent` reads a path through `DevSpec::Path`; no new
  signature for it.
- smoke-walk: the options are made in one private `open_devs(label, &[DevSpec], passphrase)`;
  `open_engine(&[NamedSource], passphrase)` (the brief's signature) and `read_image(path)` both
  call it, so the by-path open the Android smoke test still uses until S4, and the host-smoke
  comparison by path, share the one constructor. `read_source(dev, identity, ...)` walks one
  source; the descriptor check takes the file's (dev, ino), not a path.
- After a walk smoke-walk sums the engine's `io_done` write sectors over the members and fails if
  any: the engine's own count of writes, the closest to "write bios counted" that needs no engine
  change. Write and flush bios that reach a source are seen by the "read-only source: op N refused"
  line, which host-smoke.sh fails on; a `REQ_OP_FLUSH` never reaches the source and is not
  countable from outside the engine without instrumentation, which 0008 does not add.
- `FileSource::open` looks at the path (`fs::metadata`) before opening it, so a device node or a
  FIFO (whose open could block) is never opened, and checks the descriptor again after. Its errors
  are its own `OpenError` (the I/O error, not a regular file, a size no source takes), with the
  path in the message. ENODEV and ENXIO from `pread` are `Gone`, sticky; any other errno
  `Io(Os)`; each failed read is printed once with the path (the source logs, the engine does not).
- The fault source lives in `tools/host-smoke` (`fault.rs`), not in `tools/block-source`: it is
  test equipment. The harness wraps `FileSource` in it only with `--count-reads` or
  `--gone-after N`; the plain run is `FileSource` alone. host-smoke.sh takes the walk's read
  count and makes the source gone at half of it.
- The source is named by the image's last path component, as a path open names its device, so
  engine messages read as before.

## 2026-12-18: taken by session g10-s2

- `Backing` is private to `blkdev.rs`; `BlockDevice::source()` returns `Option<&dyn BlockSource>`.
- "Said once per device" is two `AtomicBool`s on `BlockDevice` (refused, malformed), set with
  `swap`: the first refused bio prints "<name>: read-only source: op N refused", the first
  malformed one its own line; `Done` and `Failed` print nothing (the source logs its errors, an
  out-of-range read is a probe's).
- The fd submit paths get the descriptor through `bio_fd()`, which returns `None` for a source;
  should one ever be reached without a descriptor, the bio fails `BLK_STS_IOERR` instead of
  panicking. A bio with no device still panics, as before.
- `capacity`, `logical_block_size` and `rotational` match on the backing; the private
  `BlockDevice::fstat` helper went (its one user, `logical_block_size`, now calls `fstat` on the
  descriptor itself).
- The CLI's `fd()` errors say "no file descriptor (opened from a block source)"; in
  `kill_btree_node` the descriptor is taken inside the `damage` closure, so the error goes the
  same way as any other damage failure ("dev N: ...").
- `BlockSource` and `BlockRead` (0006's files) take `FreeAnytime + DropAnytime + DropAtomic +
  NothingToDetach` as supertraits, in patch 0007, not by editing 0006: 0007 is what puts a source
  in a `Dev`, and 0006 stays unchanged. Supertraits rather than `unsafe impl`s on a wrapper, so
  the compiler checks each source's type (pitfalls.md).
- `open_source` tests live in `blkdev.rs` and are named `open_block_source_*`, so the S1 gate's
  `block_source` filter runs them too.

## 2026-12-17: taken by session g10-s1

- `block_source::bio::submit` prints nothing: it returns `Submitted` (`Done`, `Refused { op }`,
  `Malformed`, `Failed(SourceError)`) after completing the bio, and its caller (S2's
  `submit_bio`, which has the device) prints "refused" once per device. An out-of-range read stays
  quiet, as `blkdev.rs` keeps probes quiet.
- A bio whose segments do not add up to `bi_size` is refused (`Malformed`, `BLK_STS_IOERR`)
  before any read.
- One helper `bounce(len)` in `mod.rs` (`try_reserve_exact`, failure `Io(NoMemory)`) serves
  `Aligned` and `bio::submit`; the `NoMemory` test calls it with `usize::MAX`, since a real
  allocation failure cannot be forced in a unit test.
- A bad geometry (block size, size 0, `blocks * block size` overflow, transfer limit 0) is
  `OutOfRange` (errno `EINVAL`): no new error kind.
- `bio::submit` has no unit test in S1 (building a `Bio` with segments in a test was not tried);
  S3's fault source tests it through the engine.

## 2026-12-17: taken by session fix-5

- The JNI export `Java_org_androidbcachefs_smoke_Engine_readTree` is an `unsafe extern "system"`
  fn with a `# Safety` section (clippy `not_unsafe_ptr_arg_deref`): only the JVM calls it, and the
  qualifier does not change the ABI. No lint is allowed away.
- Gradle locks every configuration and `--write-locks` reruns every task: an up-to-date task
  skipped aapt2's resolution once, and the next build failed verification.
- The pinned NDK, JDK and shellcheck are Linux x86_64 builds; the scripts stop on any other host
  (`need_linux_x86_64`) rather than pick builds by `uname -m`: no other host is in use.
- The NDK moves to `$ABFS/toolchain/ndk-r27c`, so the hand-made `$ABFS/ndk` (identical) is not
  trusted as already checked.
- The encrypted test image is formatted with `--no_passphrase`, filled, then given a passphrase by
  `bcachefs set-passphrase` (docs/pitfalls.md).
- Our files say `GPL-2.0-only`, SPDX's current id for what `GPL-2.0` meant; the licence is the
  same.

## 2026-12-14: taken by session android-compile-1

Engineering choices of that session, recorded here when HANDOFF.md was cut down. They stand until
the owner says otherwise.

- linux-keyutils: a fixed copy in `third_party/` (bionic's errno) through `[patch.crates-io]`;
  upstream still had the bug in 0.2.6 and main. See gap G2.
- `pwritev2()`: bionic has it from API 33 only, so patch 0003 does without it; `submit_sync()` does
  an `fdatasync()` after a FUA write anyway.
- The static C libraries are built position-independent: without it liburcu's thread-locals do not
  link into a shared library.
