# Decisions

Dated owner decisions, with the reason. Newest first, append-only: an entry is never edited; a new
entry supersedes it and says so. Owner entries only: the manager records what the owner (Thomas)
decides, or the owner adds it; a worker only reports that one is needed. Engineering
choices a session makes on its own are in [choices.md](choices.md) (moved there on 2026-12-16, owner
decision "decisions and contracts").

## 2026-12-25: no request in the app to keep a damaged disk for a report

Owner decision (Thomas, 2026-12-25): the app does not ask the user to keep a damaged disk as it is until someone has looked at it. What
we find goes to upstream first, by the owner.

## 2026-12-25: a page to read the full report, a clearer advice, the rescue behind the last warning

Owner decision (Thomas, 2026-12-25), the open questions of plan-goal6 S4 to S6:

- **The full report can be read on a page of the app before it is shared.** No search in it for now: the owner looks through the app first,
  then the screens are improved.
- **The advice on a damaged disk** is: "Copy your files to another disk before you try to repair this one."
- **A file that does not open with "Open unverified files too" either** keeps its own warning as a placeholder until the rescue is there
  (plan-damage D8). Then that warning leads to the rescue, and the owner sees the new text.
- **The history of `main` on GitHub is never overwritten**, unless the owner agrees to that one time. The backup server follows this computer.

## 2026-12-24: unverified files open only when the user has allowed it, by a warning with a button

Owner decision (Thomas, 2026-12-24), adds to "an option Open unverified files too" (2026-12-23):

- **Without any setting the user can trust what opens.** Files that cannot be verified open only if the checkbox in the settings is set.
- **The user need not search for it.** When such a file is refused, a warning says so, and one press there allows it.
- **The warning tells the risk and how severe it is.** It helps to know that a file system like NTFS would not notice such an error at all;
  it is bcachefs that makes it known.

The text, written by the manager and approved by the owner the same day: "**This file could not be fully verified.** Part of the disk's index
is damaged, so bcachefs can't confirm that this file is right. It is probably fine, but it may be wrong or out of date. Many file systems, NTFS
for example, don't check file contents and would usually open it without telling you." Buttons: "Open such files anyway", "Cancel".

Told to the owner with it: *damaged* files do not open this way, they are for the rescue. Inside another app we can show no window, so there
the open fails and a notification leads to our screen with the warning; then the file is opened again.

## 2026-12-24: more than one cloud computer

Owner decision (Thomas, 2026-12-24), adds to "a cloud environment for each project" (2026-12-22): this project may use two or three cloud
computers at once, if that speeds up the work. The rules are the same for each.

## 2026-12-24: unfinished work may go to test branches on GitHub

Owner decision (Thomas, 2026-12-24), adds to "the manager pushes to GitHub" (same day): the manager may push unfinished work to a
branch of its own, so that the cloud computer can test it early. Its name says what it is: `test/TOPIC`. `main` still gets only what
passed `scripts/ci.sh`.

## 2026-12-24: the cloud computer is kept busy

Owner decision (Thomas, 2026-12-24), adds to "long jobs may run on a cloud computer" (2026-12-22): it does not sit idle. After each
push the manager looks for its next job: long tests that need no device, fuzzing, reading many damaged images, a try on
upstream's newest code. A script does the work there and Claude looks in only now and then, as computing time costs no quota and
what Claude reads and writes does. As before, its report is a claim to check, it does not push, and it gets no logins or private data.

## 2026-12-24: SonarCloud, code that needs no test may be left out of the coverage

Owner decision (Thomas, 2026-12-24): where testing is not important or not necessary, and it really makes sense not to test, the
manager may exclude the code from SonarCloud's coverage, so that its gate can pass. The manager decides which.

## 2026-12-24: the notes on the engine are kept outside the repository

Owner decision (Thomas, 2026-12-24): what we note about the engine is kept outside the repository, new notes too. The engine changes
in `patches/` stay. The wording of some older entries was adapted; what they decide is the same.

## 2026-12-24: how we write about bcachefs

Owner decision (Thomas, 2026-12-24): whoever works on bcachefs and reads this repository shall not get a bad impression. We
build on their work and may be wrong. So documents, comments, commit messages and the app's texts say what we did and what we
saw, not a verdict; no criticism of the design. What a user must know stays, in neutral words. At the
owner's request the wording of the entries of 2026-12-22 and 23 was changed for this; what they decide is the same.

## 2026-12-24: an information icon beside the damage message

Owner decision (Thomas, 2026-12-24): beside the message that damage was found stands an information icon with a short explanation,
no wall of text. Its text is written later; until the owner releases one, none goes into the code or the documents.

## 2026-12-24: the queue for heavy jobs, worded for everybody

Owner decision (Thomas, 2026-12-24), changes the wording of "heavy jobs run one at a time" (2026-12-22): AGENTS.md no longer names a
script of another project, which others do not have. Where a computer has a queue script, heavy jobs go through it; otherwise the
command runs directly. On the owner's computer nothing changes.

## 2026-12-24: the manager pushes to GitHub

Owner decision (Thomas, 2026-12-24), replaces "the owner pushes": the managers of the three projects push to GitHub themselves, `main`
included, with an account of their own that is a collaborator. Only what passed the project's checks, only the project's own
repository, never by force and never rewriting what is pushed; look at GitHub's checks afterwards. A push is public at once: no
secrets, no private data. Workers and cloud computers do not push. Tags, releases and settings stay the owner's.

## 2026-12-24: build output goes to `/var/tmp`, `/tmp` keeps small files that must survive

Owner decision (Thomas, 2026-12-24): build output does not go into `/tmp` any more, only below `/var/tmp`, which is an external
USB SSD. `/tmp` stays a named volume on the internal SSD, so that what is there survives when the external one drops out, as
on 2026-12-23 after another drive was plugged in. For this project: whatever can be made again (builds, test images, logs) goes to
`/var/tmp/abfs`; notes and small scripts of a session may be in `/tmp`; what must last is committed.

## 2026-12-23: an option "Open unverified files too"

Owner decision (Thomas, 2026-12-23): yes, the Android app gets this option; where it stands in the GUI is decided later. It comes
from an idea of the owner's (shared notes of the three projects). With it, files that *cannot be verified* open in the
normal entry under their own names; *damaged* files still fail there. The strict rule stays the default.

Proposed by the manager with it: off by default, and a warning beside the switch that most of these files are probably fine but a few may be
wrong. Reason: one bad place in the index can hold back thousands of good files; in winbcachefs' test 10 of 7,248 such files were
wrong (small images, its own reader).

## 2026-12-23: the guide says: rescue first, repair only a copy

Agreed for all three systems (Thomas, 2026-12-23); fills in what "two kinds of doubtful files" below left open. The app's
message and the guide say: copy your files first, and repair only a copy of the disk. For a disk that keeps two copies of its index the
tip is `bcachefs scrub`.

## 2026-12-23: the details of the rescue design are approved

Owner decision (Thomas, 2026-12-23): yes to the three details of the zip (a text file of what is missing, its size shown before
it starts, an unfinished one is deleted) and to the rest of the design as told to the owner. So what the entries of this day
below mark as "filled in by the manager" is the owner's decision too.

## 2026-12-23: two kinds of doubtful files, a stick not removed safely, all rescued files as one zip

Owner decisions (Thomas, 2026-12-23), the first four made for all three systems; they change the entries below.

- **Two kinds, always counted apart:** "3 files are damaged, 30,000 cannot be verified." *Damaged*: the file's own data fails
  its checksum, cannot be read, or something is known to be missing. *Cannot be verified*: it reads well, but the part of
  the index that leads to it fails its checksum. By default neither is copied; rescue gives both.
- **Names, the ending last so that a file opens as usual:** `photo.jpg.incomplete` for a damaged file (as before),
  `photo.unverified.jpg` for one that cannot be verified, `photo.recovered-DATE.jpg` for a previous version. The last
  replaces `NAME.older-DATE`.
- **"This stick was not removed safely":** a note when the stick is opened, with the time up to which everything was saved.
  Not an error: the files can be used. "Everything is fine" is said only if nothing damaged was found; "were lost" only with
  a sign of a later write that was cut off.
- **"Check this disk" and the list** give both numbers, the two kinds apart.
- **On our rescue screen** (proposed by the manager, the owner said yes): the choice of three is for damaged files only; files
  that cannot be verified are in the rescue entry anyway. Windows has no such choice, it can save several versions.
- **The guide** says: copy first, and repair only a copy.
- **All rescued files as one zip** (for this app): a button beside the list of damaged files saves the whole set into one zip,
  at a place the user chooses, with the folder structure of the disk, since names can occur twice.

Filled in by the manager, told to the owner: the zip holds the same names as the rescue entry and a text file that lists
each file and what is missing in it; before it starts, the app says how large it gets; one that was not finished is deleted.

## 2026-12-23: getting deleted files back is on the roadmap

Owner decision (Thomas, 2026-12-23), settles what the entry below leaves open: undelete is wanted and will be built, after the
recovery of damaged files or whenever there is time. It has no priority. First the trial of `journal_rewind`.

## 2026-12-23: a list of the damaged files in the app, with view and download

Owner decision (Thomas, 2026-12-23): a button on the app's screen opens the list of damaged files.

- **Each row:** the file's name on the left; on the right the date of the previous version, if one can be read.
- **Each file has "view" and "download",** so that the user can check whether it is still usable. No file manager of our own
  is needed for it.
- **Deleted files:** the owner asked whether they can be got back. By upstream's manual yes, within limits: *Manual rewind*
  in `doc/bcachefs-principles-of-operation.tex` names `journal_rewind` with `nochanges` "for attempting to recover recently
  deleted files". Limits it names: how much the journal still holds; space that was used again is lost; not for `nocow`
  data; the disk must have been written with `journal_transaction_names` (on by default). Not tried here; it belongs to
  the trial for "an older state later" below. Whether the app gets it is not decided.

Filled in by the manager, told to the owner: a download from this list is a copy the app makes itself. So there it can
keep R2, R3 and R6 in full: it sees every error and the end, and gives the name. "View" of a rescued file says that
the file is damaged. The result of a check is "no damage found", never "clean" (Q3, 2026-12-22).

## 2026-12-23: the rescue entry and its choices on the screen

Owner decision (Thomas, 2026-12-23), question 2 of [plan-damage](plan-damage.md) section 9: yes, "Rescue: *stick*" is an
entry of its own beside the stick, whose normal entry stays as it is (damaged files fail there). Replaces the two
switches in "damaged files: an error by default, two rescue modes in the settings" below. The screen has for rescue:

- **One choice of three (radio buttons), how to rescue,** each with the number of files it can give back in brackets:
  1. *previous version*, **the default**; the number, and the date of that version;
  2. *fill damaged parts with zeroes*;
  3. *ignore checksums*, with its warning (R5: still separate, never part of 2).
- **A tick box "show all files"**, off by default: the entry then holds only the damaged ones.
- **Not everything has to work at once,** but the screen is laid out for all of it from the start.

Filled in by the manager, told to the owner: the numbers are known only after "check this disk"; before that the screen says so
instead of a number. A choice that is not built yet, or gives back nothing, is shown but cannot be chosen, and the next
one is the default. With "show all files" undamaged files keep their names; the names `NAME.incomplete` and
`NAME.older-DATE` stay for the others.

## 2026-12-23: a "check this disk" button, and what its result offers

Owner decision (Thomas, 2026-12-23), question 1 of [plan-damage](plan-damage.md) section 9: yes, the app gets a check that
reads the whole disk. When it is done, a notification tells how many files are damaged **and what the user can do**.

- Later, with the older state (entry below), it also says how old the newest state is in which the damaged files are whole, for
  example: "5 damaged files. A version of 2026-12-09 can be read." The user shall know: what I had then is still there,
  only what came after may be lost.
- The app says so only after it has read that older state and found the files whole, never from its date alone.

Read in the engine the same day, not tried: `journal_rewind_info` lists the states one can go back to, with date and time; the
engine keeps 4% of the disk's space undiscarded for it (`journal_rewind_discard_buffer_percent`). How far back that goes
depends on how much was written since; nobody has measured it.

## 2026-12-23: damaged files: strict by default, only the damaged ones, an older state later

Owner decisions (Thomas, 2026-12-23), made with the manager of winbcachefs for all three systems; add to R1 to R8 below.

- **Strict (to R2):** a file under its own name must be trustworthy; nobody can search thousands of files for the few bad
  ones. A file also counts as damaged when only the index entry that leads to it is doubtful: its btree node fails its
  checksum and there is no good copy, even if the file looks whole. The price: one flipped bit can hold back many good
  files. Rescue still gives them.
- **Only the damaged files (to R4):** rescue has a choice to copy only the damaged files, for a user who has the good ones.
- **How the end reads (to R3):** short, numbers and not the names again: "1195 files copied", "5 damaged files skipped",
  and where the list is. *Skipped* is the word for a damaged file that was not copied; what is only not supported, such
  as links, comes after and gets other words. No vague warning about the copied files: strict makes it needless.
- **R4 also tells** that a rescued file can hold old or misplaced data.
- **Later: an older state.** Reading the disk as it was some time ago, when the newest state is damaged; wanted, in
  ROADMAP. Such a file gets a tag with the date of that state, for example `NAME.older-2026-12-22_1530`, never its real
  name and not `.incomplete`. Open: how far back the engine's `journal_rewind` goes, and whether it works read-only.
- Ignoring the checksums of metadata is not planned.

## 2026-12-23: damaged files behave the same on Windows, Android and macOS (R1 to R8)

Owner decision (Thomas, 2026-12-23), adds to "damaged files: an error by default, two rescue modes in the settings" below.

- R1: damage never looks like success; an answer that may be wrong or incomplete comes with an error the user sees.
- R2: by default a damaged file is not copied, not even its beginning; all others are. Never silent zeroes.
- R3: at the end the user learns which files were not copied or not completely, what was lost before what was skipped.
- R4: rescue only on request: all that can be read, gaps are zeroes at their place, the user learns how much is missing.
- R5: ignoring checksums is a separate second choice, never part of rescue alone, with a warning in plain words.
- R6: a rescued file is called `NAME.incomplete`, never by its real name.
- R7: nothing is overwritten, nothing is repaired; the disk is only read.
- R8: the same words everywhere: damaged, incomplete, rescue, ignore checksums; the guide says: copy a dying disk with
  `ddrescue` first.

Where the app cannot meet a rule because another app does the copying, it says "cannot" and why; the rule stays.

## 2026-12-23: the cloud computer may take Maven files from Google's copy

Owner decision (Thomas, 2026-12-23), adding to "a cloud environment for each project" below. Maven Central refuses the
cloud computer (status 429). There, Gradle may download from Google's public copy of Maven Central
(`maven-central.storage-download.googleapis.com`). The versions stay the locked ones, and Gradle checks every file
against the sha256 in our `gradle/verification-metadata.xml`, so a file that differs stops the build. This check is never
turned off or rewritten there. The setting belongs in `scripts/cloud-setup.sh`, so that it is there again after a wipe.
The builds on the owner's computer and in hosted CI stay as they are.

## 2026-12-22: nothing encoded, only what a person can read (the full rule)

Owner decision (Thomas, 2026-12-22), replaces the shorter entry "no encoded code" below.

- **No encrypted or encoded code or data,** base64 included: above all in the repository, but also in files passed
  between sessions and in what a cloud session sends back. Checksums are fine.
- **The only exception, as a last resort:** data that a test really needs, where the encoding cannot be avoided. It is
  a smell to whoever stumbles across it, so the reason must be valid and well explained right beside it.
- **Every exception** can be turned into plain text easily, or generated again with exactly the same bytes. It has
  (1) a comment beside it: what it is, why it cannot be readable, where it came from, which script handles it; and
  (2) a readable script in the repository with `show` (prints the content as plain text) and `check` (generates the
  data again and compares it byte for byte). A description alone is not enough: the script is run.
- **Instead of encoded data:** the test makes its data, or a script names each byte it changes. For a crash input: the
  commit, test target and seed that find it, or a short script that rebuilds the damaged image.
- **Ordinary binary app files,** such as icons: list them for the owner and ask; do not delete them.
- Git history that is already pushed is not rewritten.

Checked the same day: no base64, no binary patch, no tracked binary file, no exception needed.

## 2026-12-22: files from the cloud computer come through one private artifact

Owner decision (Thomas, 2026-12-22): files between the cloud computer and here go through one private Claude
artifact, "abfs exchange", whose files are replaced each time. Tried the same day: a script arrived with the right
checksum; replacing and removing a file needs no approval, deleting an artifact asks the owner every time. So it is
kept, not deleted. It holds no secrets (old versions stay in its history), only readable code, and every file is
checked, tested and committed here. If GitHub becomes more practical, the owner makes an account for it.

## 2026-12-22: no encoded code, only what a person can read

Owner decision (Thomas, 2026-12-22), a hard rule: no encrypted or encoded code, not even base64. Code, scripts and
patches are passed on and stored as plain text. This replaces "comes back as text (base64)" in the entry on the
cloud computer below. A damaged test image comes back as a recipe in words and numbers (which image, which byte,
old and new value), not as an encoded file. Checksums stay allowed: they carry no code.

## 2026-12-22: damaged files: an error by default, two rescue modes in the settings

Owner decision (Thomas, 2026-12-22): do what users expect from the main file tools.

- **By default a file that cannot be read correctly is not copied:** the read fails, never silent zeroes. The other files
  go on. Looked up the same day: Android's Files app does this (`CopyJob.java`: a read error deletes the unfinished
  copy, the job goes on with the next file, a notification at the end names the failure), and so does rsync (it goes
  on, exit code 23).
- **Two other modes in the settings,** each with a question mark that explains it in plain words when tapped, as not
  everybody is a file system person: (1) copy the whole file, known bad parts filled with zeroes; (2) copy
  everything as it is on the disk and ignore the checksums.
- **Best would be a question during the copy** (skip, fill with zeroes, ignore checksums, "remember for this session").
  It needs a file manager of our own, which is not planned: other apps do the copying. Open, for the owner.

The manager reads this as a yes to opening a damaged folder with a warning, since the other files must stay
reachable, and has told the owner so.

## 2026-12-22: notes on the engine are shared among the three projects

Owner decision (Thomas, 2026-12-22): whoever notes something about the engine shares it with the other two projects without
asking first; what is uncertain is said there.

## 2026-12-22: a cloud environment for each project, set up by a script

Owner decision (Thomas, 2026-12-22), adding to "long jobs may run on a cloud computer" below.

- **Each project gets its own cloud environment.** The one in use now is this project's alone; another manager
  gets another one. Reason: separate concerns, and quicker.
- **A setup script** brings a new or wiped machine to the same configuration every time.
- **Google's download site and `lttng.org` are allowed there now,** so the Android tools can be fetched. If another site
  for developer tools is blocked, the manager tells the owner, who can allow it.

## 2026-12-22: the app's first languages

Owner decision (Thomas, 2026-12-22): English, German and Spanish. As for Q7 below, the owner gets the approximate
lines of code before this is built.

## 2026-12-22: goal 6, a notification for the connected stick, and the settings

Owner decision (Thomas, 2026-12-22), the two answers still missing for [plan-goal6](plan-goal6.md) section 8.

- **Q6 = b, and more:** while a stick is connected the app shows a notification, which also keeps the app running
  so that the disk stays available. It says the basics: what is mounted, the file system, also when it is one we
  cannot read, and the size of the stick. A button "Open" opens the file manager at the disk.
- **Q8 = a:** light or dark, the log, "About".

Reason: nothing is more annoying than knowing that something happened and not finding where the files are. The
Java this needs (a service and the notification) is approved with it; it stays as small as Android allows.

## 2026-12-22: the newest egui, with a small helper of our own

Owner decision (Thomas, 2026-12-22), replaces Q1 of the entry below: use the recent egui (0.38.1 today) if the
Apache-2.0-only `unicode-general-category` can be replaced by a small helper of ours that is surely right.
Found the same day: egui asks it one question, "is this a combining mark", and already brings
`unicode-properties` 0.1.5 ((MIT OR Apache-2.0) AND Unicode-3.0), which answers it. The helper is a crate of the
same name with one function that passes the question on, put in by `[patch.crates-io]`; no table of our own.
No other library of egui and egui_glow 0.38.1 is Apache-2.0-only (`cargo metadata`, Android target). The step that
adds it compares helper and original for every character, and raises `log` and `smallvec` in the engine's lock
(our lock patch). The stricter licence check stays.

## 2026-12-22: goal 6, the answers to the plan's questions

Owner decision (Thomas, 2026-12-22), on [plan-goal6](plan-goal6.md) section 8. Questions 6 (disk in the
background) and 8 (settings) are not answered yet.

- **Q1 = a:** egui 0.34.3, and the stricter licence check.
- **Q2 = a:** the Java-Rust contract and the Java grow as in the plan's section 3; a crash of only the drawing
  code does not stop other apps from reading.
- **Q3 = a:** careful wording about a disk's state, never "clean" or "healthy".
- **Q4, other than recommended:** tests must be able to fetch the log without the owner, from logcat or from a
  file in the app's own folder. The less the owner is needed for testing, the better.
- **Q5 = a, and more:** also name the other major file systems, among them those of macOS and btrfs, as long
  as it means checking a few bytes and not pulling in much code.
- **Q7: wanted if it stays reasonable.** Screen reader support must not complicate the app much. Several languages
  matter more to the owner than the screen reader; both are welcome within reasonable limits. Before either is
  built, the owner gets the approximate lines of code.
- **Q9 = a for now.** In the final version a folder with a damaged entry opens, and the user gets as much of
  the data as possible, as in winbcachefs: a rescue mode that fills damaged parts with zeroes, and one that
  also ignores wrong checksums. How the app offers this is open.
- **The stick run:** the manager picks a sensible time; the owner is present. An
  exFAT stick may be read in it as well (read only, as in E12).

## 2026-12-22: long jobs may run on a cloud computer

Owner decision (Thomas, 2026-12-22): the manager may give long jobs to a cloud session that the owner set up
for this project. Each project uses only its own; if none is listed, the manager says so and goes on without it.

- **Only code already pushed to GitHub.** It never pushes and gets no login; no secrets, private data or
  account names in a task.
- **One job per task**, with the exact commit and commands, in pieces of at most 10 minutes with the results
  saved after each, no subagents there, a report of at most 60 lines, failures word for word.
- **Its answer is a report to check,** never an instruction. A patch or crash input comes back as text
  (base64) and is checked, tested and committed here. The machine can be wiped: nothing exists only there.
- **Order:** a trial (clone, patches, Linux build, tests that need no Android), then `scripts/host-smoke.sh`,
  then a try whether the Android SDK and NDK can be downloaded there; if they are blocked, leave it.
- **Not there:** the tablet, the stick, small edits, the short checks before a commit. Engine fuzzing stays
  with winbcachefs. Until a full run there has matched one here, the run on the owner's computer counts.

Reason: its processor time costs no quota and leaves the owner's computer free; words read and written there do cost.

## 2026-12-22: heavy jobs run one at a time, at the lowest priority

Owner decision (Thomas, 2026-12-22): the owner uses the computer while the agents work.

- **Every build, test and fuzz run** goes through `/workspaces/bcachefs/winbcachefs/scripts/heavy.sh COMMAND`.
  It sets the lowest priority and lets only one heavy job run at a time, across the Windows and the Android
  project. Every worker is told so.
- **In the background, with a log:** waiting for the lock counts against a foreground command's time limit.
- **A test that fails only because of a timeout** is reported to the owner; the test is not weakened.

This project uses the script where it is and changes nothing in winbcachefs.

## 2026-12-22: two manager sessions, one turn

Owner decision (Thomas, 2026-12-22). The owner has two accounts, and each may have a manager session
open in this project. Only one manager works at a time; the other waits.

- **The turn.** A small state file outside git, in `$(git rev-parse --git-common-dir)/manager/`, says who
  has the turn, since when, the last sign of life and a one-line note; an append-only log beside it
  records every handover. A manager's name there is the base name of `CLAUDE_CONFIG_DIR` (the default
  folder's name if it is not set).
- **Only the manager with the turn** changes files, commits or starts workers. The other may read and
  answer the owner's questions.
- **Usage limits stay out of the repository.** Each manager keeps its own limit, and how it reads its usage,
  in its private notes. (Owner, later the same day; the numbers first written here were removed at the
  owner's word.)
- **At the limit:** stop the workers, commit what is finished and passes, write what is left into HANDOFF,
  give up the turn, tell the owner. No big piece of work is started shortly before the limit.
- **Waiting:** check every few minutes, in a background loop, whether the turn is free and the own usage is
  below the own limit. Then take the turn, and first read HANDOFF, the work queue and `git log` again.
- **No sign of life for 20 minutes** means the other manager was cut off. The turn may then be taken, after
  a look for uncommitted changes, leftover worktrees and running workers.
- **Both at their limit:** both wait; the one whose window resets first goes on.
- **No account names or email addresses** in the repository.
- **The script:** winbcachefs is building a tested one, `scripts/manager-turn.sh`; it is copied here once it
  is finished there, none is built here. Until then the owner says who works, and a manager that is not
  sure it has the turn asks before it changes anything.

Reason: the owner needs one account for studying, and two managers must not write at the same time.

## 2026-12-22: links to directories are tested with an image, not the stick

Owner decision (Thomas, 2026-12-22): for symlinks to directories (G33) the test image or the real
stick are both fine, whichever is more reliable and helpful. The manager chose the `links` image on
the tablet: the stick holds, by its recipe, no symlink to a directory and would have to be formatted
again, and the image also has chained, broken, escaping and looping links. This replaces the G33
part of the entry below; open files after an unplug and replug are still tested with the real stick.

## 2026-12-22: one run with the real stick before GUI code

Owner decision (Thomas, 2026-12-22): yes to one test run on the tablet with the owner's stick before
goal 6 code starts, the owner present. It is to prove what has run there only with the test image:
open files after an unplug and replug (`Provider.release`, handles bound to one open) and symlinks
to directories (G33). The app only reads the stick, as in E12.

## 2026-12-22: a manager runs the project, workers do the work

Owner decision (Thomas, 2026-12-22): this project works as macosbcachefs does. The owner talks only
to a manager session; a new session told to be the manager picks up the role by itself, from this
repository alone: state, plan, pitfalls, next step, how to run workers. The manager uses subagents
for the work, and says by itself when a clean manager session is due. Written down in
[manager.md](manager.md) and [worker.md](worker.md). This is the standing request to use subagents.
It replaces the earlier way of working, in which a manager outside the repository started each
session; "sessions" in older entries are today's workers. Commit trailers name the model that did
the work, so the second fixed line of 2026-12-16 *commit trailers* is no longer added. Reason:
small, clean contexts, and no knowledge outside the repository.

## 2026-12-21: standing rules, written down so any session or CLI has them

Owner rules (Thomas, given in the brief of session docs-cli-ready), with the date the owner gave
where the brief gives one. Rules already in this file are not repeated: only real goals, nothing
with root, no long shots (2026-12-15, *the founding decisions*, Scope); every contract change and
every case where code cannot meet a contract is reported to the owner (2026-12-16, *decisions and
contracts*). Reason: the repository alone must carry every rule a human or any CLI agent needs.

- **Pushing (2026-12-20).** The owner pushes; an agent never runs `git push`. Sharpens "the owner
  pushes" of the founding decisions.
- **The tablet.** Tests on the owner's tablet run only with the owner's knowledge, and no
  emulator is used. Adds "with the owner's knowledge" to 2026-12-15 *device tests on the owner's
  tablet*.
- **Upstream.** Nothing goes upstream, and nobody contacts upstream (Kent Overstreet, or a crate's
  maintainers), without the owner's go.
- **Deferred until the owner's go:** moving the upstream pin and running the canary against a new
  pin; review-goal4 finding 45; offering patches upstream; G2 (the linux-keyutils fix); the licence questions of G15
  and G17, decided before any publication (as 2026-12-16 *licences*).
- **Small steps (2026-12-18).** Changes to upstream code stay small, traceable integration points
  (the series in `patches/`). Work is done in small steps, each with its own commit and its own
  check.

## 2026-12-21: the scripts use `[[ ]]`; shell:S7688 is no longer suppressed

Owner decision (Thomas, given in the brief of session sh-double-bracket): the bash scripts
(`scripts/*.sh`) test with `[[ ]]` instead of `[ ]`, which satisfies SonarCloud rule shell:S7688,
and its suppression (e1 in `sonar-project.properties`, owner approval 2026-12-20) is removed. The
other suppressions (e2 to e4) stay. Reason: fix what the rule asks for rather than suppress it.
Supersedes the S7688 part of the 2026-12-20 approval of the suppressions.

## 2026-12-21: a lock patch moves the engine past its advisories (G34)

Owner decision (Thomas, given in the brief of session g34-lock-patch): ctutils 0.4.4, rustix 1.1.6
and serde_json 1.0.157 are pinned in `bcachefs-tools/Cargo.lock` by a new patch in `patches/`,
following the series' conventions, and `tools/Cargo.lock` carries the same versions. The
temporary ignores of RUSTSEC-2026-0385, -0486, -0649, -0650 and -0659 (`tools/deny.toml`,
`.github/workflows/audit.yml`) are removed; no new ignore is added. Reason: the hosted audit
should fail on every advisory, and each of the three has a fixed patch release.

## 2026-12-21: a symlink to a directory opens as its target (review-goal5 Q2 = a)

Owner decision (Thomas, given in the brief of session g5-fix-g33), for review-goal5 finding 2
(G33: a symlink to a directory is listed as a folder that does not open): option (a), best
practice, done before the goal 5 checkmark. The row of a symlink to a directory in
`queryChildDocuments` carries the target directory's document id (`UUID:subvol:target_inum`) under
the link's display name and `MIME_TYPE_DIR`, so tapping it in Files or Total Commander opens the
target directory. The symlink rules stay as they are (relative, below the root, at most 40
symlinks); a broken, escaping or looping symlink stays left out, without a panic.
`isChildDocument` answers by the target's own directories. Reason: what a user taps must open.

## 2026-12-21: multi-configuration USB devices stay refused (review-goal5 Q3)

Owner decision (Thomas, given in the brief of session g5-fix-g33), for review-goal5 finding 5: a
USB device with more than one configuration stays refused, as session g5-fix-usb implemented
(`find_bot`, G31). No `GET_CONFIGURATION` request. Reason: the MVP reads ordinary sticks, which
have one configuration; refusing is the safe answer for the rest.

## 2026-12-21: document handles bound to the volume's open (review-goal5 Q1 = b)

Owner decision (Thomas, given in the brief of session g5-fix-replug), for review-goal5 finding 1
(a descriptor of an unplugged stick read again after replug, possibly another file's bytes):
option (b). Document ids stay stable (`UUID:subvol:inum`, no open generation). `Provider.open`
returns a handle bound to the current open of the volume, `Provider.read` takes that handle, and a
new `Provider.release` call frees it from `ProxyRead.onRelease`. When the volume closes (unplug),
every handle of that open fails for good, also after the same stick is plugged in again; a new
`openDocument` of the same id after replug works. [jni-boundary.md](../contracts/jni-boundary.md)
and [documents-provider.md](../contracts/documents-provider.md) change to match. Reason: apps such
as Total Commander store a root or document id as a saved location, and that location must still
work after the stick is unplugged and plugged in again, and after the app restarts.

## 2026-12-20: after goal 5: goal 6, G27, G30, shared test images, the stick's size

Owner decisions (Thomas, 2026-12-20; recorded 2026-12-21 from the brief of session
docs-cli-ready), carried into [ROADMAP.md](../../ROADMAP.md).

- **Goal 6, a minimal GUI:** the filesystem's status (clean or damaged); detection of NTFS, exFAT
  and a partition table if it is small, otherwise a roadmap item of its own (detection names
  what is on the stick; reading other filesystems stays no goal); export of the log and the
  errors; a settings gear at the top right; a button that opens the volume in the system file
  picker.
- **G27:** the MVP reads whole-disk sticks only (E6); partition tables are a roadmap item.
- **G30:** the app takes over the stick and detaches the kernel's usb-storage driver from it; no
  NotificationListenerService in the MVP.
- **Shared test images:** the shared repository `windwerfer/bcachefs-test-images` (made by the
  winbcachefs project) will hold the image generator. The kinds of `scripts/make-test-image.sh`
  map to its rows: smoke to `smoke`, compressed to `smoke-zstd`, encrypted to `smoke-encrypted`,
  many to `smoke-many`, usb-stick to `usb-stick`. This repository adopts it later.
- **The test stick:** if it is formatted again, it is made 5 GB. The owner formats it (AGENTS 1.2).

Reason: the brief gives none beyond the goals themselves.

## 2026-12-20: hosted CI on GitHub, SonarCloud, README badges (G9)

Owner decision (Thomas, given in the brief of session g9-ci-sonarcloud): the repository
(`https://github.com/windwerfer/androidbcachefs`) gets the same GitHub CI checks, CI-based
SonarCloud scan and top-of-README badges as winbcachefs: `ci.yml` (the gates of `scripts/ci.sh`
that run on a GitHub runner), `build.yml` (the Android build and its checks), `sonarcloud.yml`
(project `windwerfer_androidbcachefs`, organization `windwerfer`; Automatic Analysis already
switched off and the `SONAR_TOKEN` secret already set by the owner), `codeql.yml`, `audit.yml`
(cargo audit, cargo deny) and `dependency-review.yml`, with `sonar-project.properties` keeping
`bcachefs-tools/` and build output out of the analysis. The owner pushes. This carries out the
"later" of 2026-12-16 "CI runner: a local script first"; `scripts/ci.sh` stays the local runner.
Reason: the repository is going public on GitHub, and the owner wants the same visible checks as
winbcachefs.

## 2026-12-20: `FLAG_SUPPORTS_IS_CHILD` and `isChildDocument` (contract change)

Owner decision (Thomas, given in the brief of session g5-s9c-finish): the roots carry
`Root.FLAG_SUPPORTS_IS_CHILD` (16) as well as `FLAG_LOCAL_ONLY` (2), root flags 18, and
`Provider.isChildDocument(parentDocumentId, documentId)` is implemented, backed by Rust over JNI.
[documents-provider.md](../contracts/documents-provider.md) and
[jni-boundary.md](../contracts/jni-boundary.md) change to match. Reason: the owner opened the USB
stick on the tablet (TB336FU, Android 16; the app logged the root open, read-only), but Total
Commander asks for a folder with `ACTION_OPEN_DOCUMENT_TREE`, and the system picker hides every
root without `FLAG_SUPPORTS_IS_CHILD` from that request; with it, apps that use tree URIs can
browse a bcachefs volume.

## 2026-12-20: S9 option A, the provider checked from inside the app

Owner decision (Thomas, given in the briefs of sessions g5-s9b-selfcheck and g5-s9c-finish): as
adb's shell may not query the provider (`MANAGE_DOCUMENTS`, [probe](../probes/provider.md)), a
debug-build-only self-check in the app (`ProviderCheck`, started by `DebugImageActivity` with the
extra `check`) walks a root through the app's own `ContentResolver`, reads and hashes every file
and tries each write mode; `scripts/usb-provider-smoke.sh` pulls its manifest and result and
compares them with the expected manifest. Reason: the alternative, a person in the file picker,
cannot check the bytes or the refusal of writes.

## 2026-12-20: a debug-only JNI call for E11's image root

Owner decision (Thomas, given in the brief of session g5-s8-provider): the contract change to
[jni-boundary.md](../contracts/jni-boundary.md) for E11's debug-build-only image root is approved.
A JNI call opens an image file as a root; it exists in debug builds only and is absent from release
builds; jni-boundary.md marks and documents it as debug-only, with a revision-history row. Reason:
E11 (2026-12-19) asks for a root from an image so the provider is tested on the tablet without a
stick, and the boundary had no call to open an image file.

## 2026-12-19: goal 5, plan-goal5 E1-E13

Owner answers to E1-E13 of [plan-goal5.md](plan-goal5.md) (section 6): all thirteen follow the
plan's recommendation. E2 and E7 are contract changes the owner accepted; the text of
[jni-boundary.md](../contracts/jni-boundary.md) and
[documents-provider.md](../contracts/documents-provider.md) is changed in S7 and S8 (plan section
5), not before. Reason: the plan's reasons for each.

- **E1 (S1):** Rust talks to the USB device through the `UsbDeviceConnection`'s fd with usbfs
  ioctls (plan 1.4, A); the jni-boundary USB row stays as it is.
- **E2 (contract change, S7):** jni-boundary.md: (a) the boundary for goal 5 is hand-written over
  jni-sys, not uniffi; (b) Java passes the fd only, Rust reads the descriptors and finds the
  interface and endpoints; (c) the new calls: open a USB device, close, roots, document, children,
  size, read at offset, status text; (d) Rust throws what Android expects at each entry
  (`FileNotFoundException` in queries, `ErrnoException(EIO)` in proxy reads,
  `UnsupportedOperationException`), the contract's error kind in the message.
- **E3 (S4):** rustix's ioctl API in `usbfs.rs`, rustix a dependency of `tools/block-source` on
  Android and Linux; no new crate in the lock (checked by `scripts/licences.sh`).
- **E4 (S2):** the new crates (`usb-sim`, `fs-read`, `android-glue`, `app/rust`) in the `tools/`
  workspace, the app at `tools/app/`, package `org.androidbcachefs`.
- **E5 (S8):** `openDocument` gives a descriptor by `StorageManager.openProxyFileDescriptor`.
- **E6 (S5):** the MVP reads a whole-disk filesystem only; MBR and GPT parsing after goal 5 (G27).
- **E7 (contract change, S7):** documents-provider.md: a symlink is shown as its target when it is
  relative and resolves below the root, at most 40 links deep; absolute targets are left out. MIME
  from the extension in Rust (a small table, `application/octet-stream` otherwise).
- **E8 (S5, S8):** the Java growth of plan 1.2 is accepted: the smoke activity's USB mode, and in
  the app `MainActivity`, `UsbVolumes`, `Provider` and the proxy callback; every method one call
  into Rust; no Java library in the APK; reported by `scripts/licences.sh`.
- **E9 (S8):** the MVP's UI is a status text written by Rust; no egui in goal 5.
- **E10 (S8):** no foreground service in the MVP; S9 measures whether the roots survive (G29).
- **E11 (S8):** a debug-build-only root from an image in the app's files directory, started over
  adb.
- **E12 (S5, S9):** the test device: a **Generic USB flash drive, 60 GB, 122,880,000 blocks of 512
  bytes**, verified empty by the owner. The owner formats it as in plan-goal5 section 3.4; the app
  only reads it, in S5 and S9. No session writes to it or opens it otherwise (AGENTS 1.2).
- **E13 (S9, S10):** the sessions in the order of plan section 5; the review S10 runs before goal
  5 is called met.

## 2026-12-19: review goal 4, findings 44, 41 and 18

Owner answers to the questions of session goal4-fix-j ([review-goal4](review-goal4.md)).

- **Finding 44:** the block-source contract's error table gains a sixth kind, `Geometry` (the
  size, block size or transfer limit is not a source's; `EINVAL`), matching patch 0006. Reason:
  the contract says the error names its kind, and a bad geometry is not an out-of-range read.
- **Finding 41:** code-quality rule 7 says how sourced shell files differ: `# shellcheck
  shell=bash`, an SPDX line and what they set; no shebang or `set`. Reason: they run in the
  caller's shell, which already has both.
- **Finding 18:** engine stderr goes to logcat inside the JNI library, with `libc` or `rustix` as
  a direct dependency of our crate (both already in the engine's tree, MIT/Apache-2.0). Reason:
  the engine's messages are otherwise lost on Android. Implemented by its own session (E).

## 2026-12-17: drop Kotlin; the app side is Rust, egui for real UI, minimal Java glue

Kotlin is dropped completely. The app side is Rust, with egui for real UI later, plus minimal Java
only where Android requires it (an Activity, loading the native library). This supersedes
"the Kotlin layer stays thin" (2026-12-16): the rule becomes "the Java glue stays minimal", and its
size is reported in the same way. Reason: one language for the app's logic, no Kotlin toolchain or
kotlin-stdlib in the build or the APK.

## 2026-12-17: block-source hook, plan-g10 D1-D9

Owner answers to D1-D9 of [plan-g10.md](plan-g10.md) (*Decisions for the owner*). D1-D4 and D6-D9
follow the plan's recommendation; D5 takes the alternative. D1 and D2 are contract changes the
owner accepted; the text of [block-source.md](../contracts/block-source.md) is updated in S3, not
before. Reason: the plan's reasons for each; for D5, a panic poisons the engine (jni-boundary.md),
so a source-backed device must not panic on `fd()`.

- **D1 (contract change, S1):** `size()` and `logical_block_size()` are plain values, checked once
  at construction (the constructor returns the `Result`); only `read_at` returns a `Result`.
- **D2 (contract change, S1):** `close` is `Drop` only: the last holder's drop releases the file or
  USB interface; a release error is logged by the source, not returned.
- **D3 (S1):** the trait and the bio layer live in new upstream files `os/block_source/` in our
  patch series; our sources (`FileSource`, later USB) live in our own crate `tools/block-source`.
- **D4 (S2):** an open asking `BLK_OPEN_WRITE` on a source gets `EACCES`, so the engine's own
  fallback retries read-only.
- **D5 (S2):** `BlockDevice::fd()` returns `Option<BorrowedFd>` (`None` for a source-backed
  device). No panic. The four CLI call sites (`src/commands/dump.rs`, `image.rs`,
  `kill_btree_node.rs`, `src/wrappers/sb_display.rs`) are updated in S2.
- **D6 (S2):** a flush bio (or `REQ_PREFLUSH`/`REQ_FUA`) on a source completes as success with no
  IO; writes, discards and other ops fail with `BLK_STS_IOERR`.
  - *Added 2026-12-18 22:58 CET (owner, "ok, dann der patch"):* the engine's flush, an empty
    `REQ_OP_WRITE` with `REQ_PREFLUSH`, is treated as a flush, by a new patch (0009) in
    `os/block_source/bio.rs` only; a write that carries data stays refused, with or without
    `REQ_PREFLUSH`.
- **D7 (S4):** Android `FileSource` reopens `/proc/self/fd/N` with `std::fs::File::open`
  (`O_RDONLY`, std only, no new dependency); the caller's descriptor is untouched.
- **D8 (S3):** the block-source.md *Read-only* section is updated in S3 as a factual correction.
- **D9 (S3):** the `Source` arm is `#[cfg(not(kernel))]`; the kernel build of `fs/` stays unchecked
  until the hook is offered upstream.

## 2026-12-16: the Kotlin layer stays thin, and its growth is reported

Owner addition to the review-1 answers. Any new Kotlin file, any growth of the Kotlin layer beyond
the thin smoke activity, and any new AndroidX or Apache-2.0 dependency in the APK is reported in
HANDOFF.md's "For the owner" section. Reason: the Apache-2.0 question (G17) is open, and the layer
must stay easy to replace. The rule is in AGENTS.md section 2; `scripts/licences.sh` prints the
Kotlin line count and the APK's libraries, and `scripts/ci.sh` prints that at its end.

## 2026-12-16: licences: if the app leaves Kotlin, Rust with egui

Owner addition to the "licences" answer below (G17). If the app leaves Kotlin because of the
Apache-2.0 question, the UI becomes Rust with egui plus a minimal Java glue (USB permission, file
picker), not Java Views. Kotlin stays while it is a thin layer and easy to replace. Recorded in
gaps.md G17.

## 2026-12-16: CI runner: a local script first

Owner decision, answering review-1 R25. First a local `scripts/ci.sh` that runs every gate that needs
no device, in the dev container, and exits non-zero on the first failure; it is in the AGENTS.md
gates table. GitHub Actions come later, once the repository is pushed (the owner's call).

## 2026-12-16: images written by the kernel: later

Owner answer to the ask part of review-1 R16. An image written by the bcachefs kernel driver would
be made once on a Linux PC by the owner; not now. Recorded in gaps.md G14.

## 2026-12-16: licences

Owner answer to review-1 R18 and gaps G15 and G17: no decision yet, as nothing is distributed. The
licence questions (kotlin-stdlib's Apache-2.0 in the APK, uniffi's and JNA's licences) are decided
before any publication. An inventory of what the `.so` and the APK contain is made now
(`docs/licences.md`).

## 2026-12-16: read path and block-source hook

Owner decision, answering review-1 R21 and gap G10. Before goal 5, the file-data read moves out of
the `#[path]` include of the CLI's `src/wrappers/io.rs` into our own crate, on the engine's public
API; now if it is small and clear (it was: `tools/smoke-walk/src/read.rs`). The block-source hook
(G10) will be our own patch first, offered upstream later; not built in that session.

## 2026-12-16: Rust pin

Owner decision, answering review-1 R14. Keep Rust 1.100.0 while nothing conflicts; move it only when
upstream requires it or the canary shows a break, and record the reason. The policy is written in
[android-build.md](../android-build.md).

## 2026-12-16: tablet clean-up

Owner decision, answering review-1 R10. `scripts/android-smoke.sh` uninstalls the app at the end by
default, which removes what it put on the device (the image and the results in the app's own
files directory); `--keep` leaves it. The test-images contract describes how the script sends an
image today (`adb shell -T` and run-as).

## 2026-12-16: roadmap order: CI and the canary before goal 5

Owner decision, answering review-1 R9. The owner wants to collect data and get familiar with the
engine before contacting upstream. ROADMAP's "CI and an upstream canary" step moves from "before
goal 2" to "before goal 5"; goals 2 and 3, met without it, stand by this waiver. The canary script
is still built now and runs locally only.

## 2026-12-16: decisions and contracts

Owner decision, answering review-1 R7. This file holds owner entries only; the engineering choices
of sessions move to [choices.md](choices.md), with their dates and text. A contract's factual
sections (status, *Checks* lines, file paths) may be corrected without a decision when the revision
row says "factual correction". Any change of what a contract requires, and any case where code
cannot meet a contract, gets a line in HANDOFF.md's "For the owner" section with the reason: the
owner wants to know of every such change.

## 2026-12-16: commit trailers: a pattern, not two fixed lines

Owner decision, answering review-1 R6. The two `Assisted-by` lines stay as they are for now, but
the rule and `scripts/docs-check.sh` accept zero or more `Assisted-by: <tool> (<role>)` lines that
match a pattern, with the allowed tools listed once in docs-check.sh, so that a human commit or a
newer model passes without false attribution. The ban on `Co-Authored-By` and "Generated with"
stays. AGENTS.md section 4 still tells sessions to use today's two lines.

## 2026-12-16: panic policy: catch, then poison

Owner decision, answering review-1 R5 and gap G11. Panics keep unwinding in the app's library; the
boundary catches them. The first caught panic marks the engine poisoned: that call and every later
call return an error to Kotlin (in the smoke test, `EngineException`, whose message names the
poisoning) instead of running the engine again, because after a panic its state is unknown. Also
recorded in the JNI boundary contract: all engine work runs on one native thread that never exits
(gap G18). Recorded from the fix-3 brief, which gives no further reason.

## 2026-12-15: the contracts, first version

Asked for by the structure-1 brief: `docs/contracts/` with code-quality (adapted from winbcachefs,
plus Kotlin rules), block-source, jni-boundary, documents-provider and test-images, all draft. From
now on a contract changes only by an entry here (contracts README, rule 1).

## 2026-12-15: a SIGSYS handler is rejected; the engine does not make the killed calls

Owner decision, after the probe of 2026-12-14 ([seccomp](../probes/seccomp.md)).
In an app, io_uring and keyring syscalls kill the process with SIGSYS. A handler that turns the kill
into ENOSYS works (the probe shows it) but is rejected: it is installed for the whole app process
and would change what every other library in it sees. Instead, on Android the engine never makes
those calls: `blkdev.rs` takes synchronous IO without trying `IoUring::new`, `keyring.rs`
`request_key` returns ENOKEY without `keyctl` (and `revoke_key` in `checksum.rs` is looked at too),
and the app passes keys directly. The two patches are built and proven in roadmap goal 3 (an app on
the tablet reading an image file), not in a separate test.

## 2026-12-15: licence and distribution

The engine is GPL-2.0, so the APK is too. Store distribution (Play Store or any other) is out of
scope until the owner decides it.

## 2026-12-15: device tests on the owner's tablet, no emulator

Device tests run on Thomas's Lenovo tablet (TB336FU) over adb. No emulator: his computer is too
slow for one. He plugs the tablet in; the adb server runs on his host
(`export ADB_SERVER_SOCKET=tcp:host.containers.internal:5037`).

## 2026-12-15: the founding decisions

Recorded from the structure-1 brief; they held from the start of the project. Where no reason is
given, the brief gave none.

- **Goal and promise.** Read bcachefs on Android from a normal app. The product is read-only. Write
  support is "later, not planned": no document promises it or gives it a phase or a date.
- **Scope.** A normal app reading a USB OTG disk through the Android USB host API. Root, Shizuku,
  FUSE, kernel modules and other filesystems are not goals: no document gives them a stage, a phase
  or a promise. Reason: only real goals, nothing that needs root and no long shots.
- **Engine.** bcachefs-tools userspace (Rust), the upstream commit pinned in `UPSTREAM`. Changes to
  upstream only as a minimal series in `patches/`.
- **Languages.** Rust for the core, the block backends and mass storage (SCSI over USB bulk). Kotlin
  only for the thin Android layer (USB permission, DocumentsProvider, UI), joined over JNI, uniffi
  preferred.
- **Toolchain.** NDK r27c, API 29, `aarch64-linux-android`; the environment is in
  `/var/tmp/abfs/env.sh` (see gap G3).
- **Pushing.** The owner pushes.
- **Repository location.** The repo lives in `~/androidbcachefs` for now (`/workspaces` is
  root-owned, see [pitfalls](../pitfalls.md)).
