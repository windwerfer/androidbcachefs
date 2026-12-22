#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-2.0-only
"""Tests of manager-turn.sh, in temporary repositories, with a fake `claude` and a fake clock: `date`, `sleep`
and `timeout` are fakes too, so nothing waits. An event is a shell script the fake `sleep` runs once its time
has come.

usage: python3 -I scripts/test_manager_turn.py
"""

import json
import os
import shutil
import subprocess
import tempfile
import unittest

SCRIPT = os.path.join(os.path.dirname(os.path.abspath(__file__)), "manager-turn.sh")
START = 1_700_000_000
MINUTE = 60
ROUNDS = 30

REAL = {name: shutil.which(name) for name in ("date", "sleep", "timeout")}
FAKES = {
    "date": f"""
        if [ "$*" = +%s ]; then cat "$FAKE/clock"; else exec {REAL["date"]} "$@"; fi
        """,
    "sleep": """
        now=$(($(cat "$FAKE/clock") + $1))
        echo $now >"$FAKE/clock"
        for event in "$FAKE"/events/*; do
          [ -e "$event" ] && [ "${event##*/}" -le $now ] || continue
          mv "$event" "$FAKE/running" && sh "$FAKE/running" >>"$FAKE/events.log" 2>&1
        done
        if [ $now -gt "$(cat "$FAKE/deadline")" ]; then echo "DEADLINE of the test"; kill $PPID; fi
        """,
    # timeout -k 5 SECONDS COMMAND...
    "timeout": f"""
        shift 3
        exec {REAL["timeout"]} "$(cat "$FAKE/timeout")" "$@"
        """,
    # The first line of `readings` is this answer; the last line stays.
    "claude": f"""
        inside=$(git rev-parse --is-inside-work-tree 2>/dev/null || echo false)
        echo "$(cat "$FAKE/clock") $inside" >>"$FAKE/calls"
        read -r five week seconds <"$FAKE/readings"
        [ "$(wc -l <"$FAKE/readings")" -le 1 ] || sed -i 1d "$FAKE/readings"
        [ -z "$seconds" ] || echo $(($(cat "$FAKE/clock") + seconds)) >"$FAKE/clock"
        case $five in
          fail) exit 1 ;;
          garbage) echo "not JSON"; exit 0 ;;
          hang) exec {REAL["sleep"]} 60 ;;
        esac
        windows=
        [ $five = - ] || windows="\\"five_hour\\":{{\\"utilization\\":$five}}"
        [ $week = - ] || windows="$windows${{windows:+,}}\\"seven_day\\":{{\\"utilization\\":$week}}"
        echo '{{"type":"system"}}'
        echo "{{\\"type\\":\\"rate_limit_event\\",\\"rate_limit_info\\":{{\\"unifiedWindows\\":{{$windows}}}}}}"
        [ $five != 1.0 ] || exit 1
        """,
}


def write(path, text, mode=0o644):
    with open(path, "w") as f:
        f.write(text)
    os.chmod(path, mode)


class Turn(unittest.TestCase):
    def setUp(self):
        temp = tempfile.TemporaryDirectory()
        self.addCleanup(temp.cleanup)
        self.root = os.path.realpath(temp.name)
        self.fake = os.path.join(self.root, "fake")
        self.repo = os.path.join(self.root, "repo")
        os.makedirs(os.path.join(self.fake, "events"))
        os.makedirs(os.path.join(self.fake, "bin"))
        for name, body in FAKES.items():
            write(os.path.join(self.fake, "bin", name), "#!/bin/sh\n" + body, 0o755)
        self.set("clock", START)
        self.set("deadline", START + 180 * MINUTE)
        self.set("timeout", 20)
        self.set("readings", "0.10 0.10")
        self.set("calls", "")
        self.git("init", "-q", "-b", "main", self.repo, cwd=self.root)
        write(os.path.join(self.repo, "file"), "one\n")
        self.git("add", "file")
        self.git("commit", "-q", "-m", "First")
        self.state = os.path.join(self.repo, ".git", "manager", "turn.json")

    def set(self, name, value):
        write(os.path.join(self.fake, name), f"{value}\n" if value != "" else "")

    def clock(self):
        with open(os.path.join(self.fake, "clock")) as f:
            return int(f.read())

    def pass_time(self, seconds):
        self.set("clock", self.clock() + seconds)

    def calls(self):
        with open(os.path.join(self.fake, "calls")) as f:
            return [line.split() for line in f]

    def env(self, account="one", watch=None):
        env = {k: v for k, v in os.environ.items() if not k.startswith(("GIT_", "CLAUDE", "MANAGER_TURN"))}
        env.update(PATH=os.path.join(self.fake, "bin") + os.pathsep + os.environ["PATH"], FAKE=self.fake,
                   CLAUDE_CONFIG_DIR=f"/nowhere/{account}/", MANAGER_TURN_WATCH_PID=str(watch or os.getpid()),
                   GIT_CONFIG_GLOBAL=os.devnull, GIT_CONFIG_SYSTEM=os.devnull,
                   GIT_AUTHOR_NAME="T", GIT_AUTHOR_EMAIL="t@example.invalid",
                   GIT_COMMITTER_NAME="T", GIT_COMMITTER_EMAIL="t@example.invalid")
        return env

    def git(self, *args, cwd=None):
        subprocess.run(["git", *args], cwd=cwd or self.repo, env=self.env(), check=True, capture_output=True)

    def popen(self, account, *args, cwd=None, watch=None):
        return subprocess.Popen([SCRIPT, *args], cwd=cwd or self.repo, env=self.env(account, watch), text=True,
                                stdin=subprocess.DEVNULL, stdout=subprocess.PIPE, stderr=subprocess.STDOUT)

    def turn(self, code, account, *args, **kwargs):
        """Run the script, check its exit code and return its output."""
        process = self.popen(account, *args, **kwargs)
        try:
            out = process.communicate(timeout=600)[0]
        finally:
            process.kill()
        self.assertEqual(process.returncode, code, out)
        return out

    def ends(self, code, says, account, *args, **kwargs):
        """The same, and the last line holds @says."""
        out = self.turn(code, account, *args, **kwargs)
        self.assertIn(says, out.splitlines()[-1])
        return out

    def event(self, minutes, account, *args):
        """At START + @minutes, @account runs the script; or, without an account, a shell command."""
        command = f'CLAUDE_CONFIG_DIR=/nowhere/{account} "{SCRIPT}" {" ".join(args)}' if account else args[0]
        write(os.path.join(self.fake, "events", str(START + int(minutes * MINUTE))), command + "\n")

    def load(self):
        with open(self.state) as f:
            return json.load(f)

    def held_by(self, account):
        self.turn(0, "one", "init")
        self.turn(0, account, "take")

    def worktree(self, name):
        path = os.path.join(self.root, name)
        self.git("worktree", "add", "-q", "-b", name, path)
        return path


class Take(Turn):
    def test_one_of_many_wins(self):
        self.turn(0, "one", "init")
        for n in range(ROUNDS):
            accounts = ["one", "two", "three", "four"]
            running = {a: self.popen(a, "take") for a in accounts}
            codes = {}
            for account, process in running.items():
                process.communicate(timeout=60)
                codes[account] = process.returncode
            self.assertEqual(sorted(codes.values()), [0, 3, 3, 3], f"round {n}")
            winner = next(a for a, code in codes.items() if code == 0)
            self.assertEqual(self.load()["holder"], winner)
            self.turn(0, winner, "release", "done")

    def test_refused_while_the_other_is_alive(self):
        self.held_by("one")
        before = self.load()
        self.pass_time(19 * MINUTE)
        self.ends(3, "wait", "two", "take")
        self.ends(3, "one holds the turn", "two", "take", "--after-crash")
        self.assertEqual(self.load(), before)

    def test_stale(self):
        self.turn(0, "one", "init")
        self.turn(0, "one", "take")
        self.turn(0, "one", "release", "stopped at $(touch pwned) `x` %s")
        self.turn(0, "one", "take")
        tree = self.worktree("left")
        write(os.path.join(self.repo, "new-file"), "x")
        self.pass_time(20 * MINUTE)
        self.ends(4, "--after-crash", "two", "take")
        self.assertEqual(self.load()["holder"], "one")
        out = self.ends(0, "the turn is yours", "two", "take", "--after-crash")
        for expected in (f"worktree {tree}\n", "?? new-file", "stopped at $(touch pwned) `x` %s"):
            self.assertIn(expected, out)
        self.assertFalse(os.path.exists(os.path.join(self.repo, "pwned")))
        self.assertEqual((self.load()["holder"], self.load()["seen"]), ("two", self.clock()))
        self.turn(3, "one", "take")

    def test_own_turn_is_refreshed(self):
        self.held_by("one")
        self.pass_time(25 * MINUTE)
        self.ends(0, "ALREADY HELD", "one", "take")
        state = self.load()
        self.assertEqual((state["since"], state["seen"]), (START, self.clock()))
        self.turn(3, "two", "take")

    def test_a_clock_set_back_does_not_keep_a_turn(self):
        self.held_by("one")
        self.pass_time(-24 * 60 * MINUTE)
        self.turn(4, "two", "take")

    def test_shared_with_worktrees(self):
        tree = self.worktree("side")
        self.held_by("one")
        self.turn(3, "two", "take", cwd=tree)
        self.assertIn("held by one", self.turn(0, "two", "status", cwd=tree))
        self.turn(0, "one", "release", f"left: {tree}", cwd=tree)
        self.turn(0, "two", "take")

    def test_log(self):
        self.held_by("one")
        self.turn(0, "one", "release", "a note")
        self.pass_time(MINUTE)
        self.turn(0, "two", "take")
        with open(os.path.join(os.path.dirname(self.state), "log")) as f:
            rows = [line.rstrip("\n").split("\t")[1:] for line in f]
        self.assertEqual(rows, [["one", "init", ""], ["one", "take", ""], ["one", "release", "a note"],
                                ["two", "take", ""]])


class Release(Turn):
    def test_only_the_holder(self):
        self.turn(0, "one", "init")
        self.turn(6, "one", "release", "x")
        self.turn(0, "one", "take")
        self.turn(6, "two", "release", "x")
        self.assertEqual(self.load()["holder"], "one")

    def test_clean(self):
        self.held_by("one")
        self.turn(0, "one", "release", "all merged")
        self.assertEqual((self.load()["holder"], self.load()["note"]), ("", "all merged"))
        self.assertIn("all merged", self.turn(0, "two", "take"))

    def test_uncommitted_changes_must_be_named(self):
        self.held_by("one")
        write(os.path.join(self.repo, "file"), "two\n")
        self.ends(5, "uncommitted", "one", "release", "done")
        self.assertEqual(self.load()["holder"], "one")
        self.turn(0, "one", "release", "uncommitted: file")

    def test_worktrees_must_be_named(self):
        self.held_by("one")
        short, longer = self.worktree("tree"), self.worktree("tree2")
        self.assertIn(f"path {short}\n", self.turn(5, "one", "release", f"left: {longer}"))
        self.turn(5, "one", "release", "left: tree, tree2")
        write(os.path.join(short, "file"), "two\n")
        self.turn(5, "one", "release", f"left: {short}, {longer}")
        self.turn(0, "one", "release", f"left: {short}, {longer} (uncommitted)")

    def test_a_deleted_worktree_is_still_a_leftover(self):
        self.held_by("one")
        shutil.rmtree(self.worktree("gone"))
        self.turn(5, "one", "release", "done")

    def test_note_is_one_line(self):
        self.held_by("one")
        for note in ("", "  ", "a\nb"):
            self.turn(2, "one", "release", note)


class Hold(Turn):
    def setUp(self):
        super().setUp()
        self.held_by("one")

    def test_each_limit(self):
        for reading, limits, says in (("0.50 0.20", ("50", "70"), "5-hour window 50% of 50%"),
                                      ("0.20 0.50", ("70", "50"), "week 50% of 50%"),
                                      ("1.0 0.50", ("70", "70"), "5-hour window 100% of 70%")):
            with self.subTest(reading):
                self.set("readings", "0.10 0.10\n0.49 0.49\n" + reading)
                self.set("calls", "")
                out = self.ends(10, "LIMIT REACHED: " + says, "one", "hold", *limits)
                self.assertIn("release", out.splitlines()[-1])
                self.assertEqual(len(self.calls()), 3)

    def test_sign_of_life_every_5_minutes(self):
        self.set("readings", "0.1 0.1 60\nfail\n0.1 0.1 60\nfail\n0.1 0.1\n0.8 0.1")
        for minutes in (4, 9, 14, 19, 24):
            self.event(minutes, "two", "take")
        self.ends(10, "LIMIT", "one", "hold", "70", "70")
        with open(os.path.join(self.fake, "events.log")) as f:
            self.assertEqual(f.read().count("REFUSED: one holds the turn and is alive"), 5)
        times = [int(at) for at, _ in self.calls()]
        self.assertEqual(times, [START + 5 * MINUTE * n for n in range(6)])
        self.assertEqual({inside for _, inside in self.calls()}, {"false"})

    def test_three_failed_readings(self):
        self.set("readings", "0.1 0.1\nfail\ngarbage\n- 0.1")
        self.ends(11, "NO READING", "one", "hold", "70", "70")
        self.assertEqual(len(self.calls()), 4)

    def test_a_missing_window_is_no_reading(self):
        for reading in ("0.1 -", "- 0.1", "- -", "null null"):
            with self.subTest(reading):
                self.set("readings", reading)
                self.ends(11, "NO READING", "one", "hold", "70", "70")

    def test_a_reading_that_hangs(self):
        self.set("timeout", 0.3)
        self.set("readings", "hang")
        self.ends(11, "NO READING", "one", "hold", "70", "70")

    def test_a_good_reading_after_failed_ones(self):
        self.set("readings", "fail\nfail\n0.1 0.1\nfail\nfail\n0.1 0.1\n0.1 0.95")
        self.ends(10, "LIMIT", "one", "hold", "70", "70")
        self.assertEqual(len(self.calls()), 7)

    def test_released_or_taken_over(self):
        self.event(7, "one", "release", "done")
        self.ends(13, "holder now: nobody", "one", "hold", "70", "70")
        released = self.load()
        self.assertEqual((released["holder"], released["seen"]), ("", released["since"]))
        self.assertLess(self.clock(), START + 8 * MINUTE)

        self.turn(0, "one", "take")
        self.event(12, "one", f'release x; CLAUDE_CONFIG_DIR=/nowhere/two "{SCRIPT}" take')
        self.ends(13, "holder now: two", "one", "hold", "70", "70")
        self.assertEqual(self.load()["seen"], self.load()["since"])

    def test_released_and_taken_again(self):
        self.event(7, "one", f'release x; CLAUDE_CONFIG_DIR=/nowhere/one "{SCRIPT}" take')
        self.ends(13, "TURN OVER", "one", "hold", "70", "70")
        self.assertEqual(self.load()["seen"], self.load()["since"])

    def test_superseded(self):
        self.set("readings", "0.1 0.1\n0.1 0.1\n0.95 0.1")
        self.event(7, "one", "hold 70 70")
        self.ends(14, "SUPERSEDED", "one", "hold", "70", "70")
        with open(os.path.join(self.fake, "events.log")) as f:
            self.assertIn("LIMIT REACHED", f.read())

    def test_not_the_holder(self):
        self.turn(6, "two", "hold", "70", "70")
        self.assertEqual(self.calls(), [])

    def test_session_gone(self):
        session = subprocess.Popen([REAL["sleep"], "1000"])
        self.addCleanup(session.wait)
        self.addCleanup(session.kill)
        self.event(12, None, f"kill -9 {session.pid}")
        self.ends(12, "SESSION GONE", "one", "hold", "70", "70", watch=session.pid)
        self.assertEqual(self.load()["seen"], START + 10 * MINUTE)
        self.assertEqual(self.load()["holder"], "one")
        session.wait()
        self.turn(1, "one", "hold", "70", "70", watch=session.pid)

    def test_session_pid_reused(self):
        proc = os.path.join(self.root, "proc")
        os.makedirs(os.path.join(proc, "77"))
        stat = os.path.join(proc, "77", "stat")
        write(stat, "77 (a (b) c) S " + "0 " * 18 + "1234 0\n")
        with open(SCRIPT) as f:
            text = f.read()
        self.assertIn('"/proc/$1/stat"', text)
        write(os.path.join(self.root, "copy.sh"), text.replace('"/proc/', f'"{proc}/'), 0o755)
        self.event(12, None, f"sed -i s/1234/1235/ '{stat}'")
        process = subprocess.run([os.path.join(self.root, "copy.sh"), "hold", "70", "70"], cwd=self.repo, text=True,
                                 env=self.env("one", 77), capture_output=True, timeout=600, check=False)
        self.assertEqual(process.returncode, 12, process.stdout + process.stderr)
        self.assertEqual(self.load()["seen"], START + 10 * MINUTE)

    def test_session_found_above_a_shell_that_outlives_it(self):
        session = os.path.join(self.root, "claude")
        write(session, f"""#!/bin/bash
sh -c '"{SCRIPT}" hold 70 70; echo "exit $?"' &
wait
""", 0o755)
        env = self.env("one")
        del env["MANAGER_TURN_WATCH_PID"]
        process = subprocess.Popen([session], cwd=self.repo, env=env, text=True, stdout=subprocess.PIPE,
                                   stderr=subprocess.STDOUT)
        self.event(12, None, f"kill -9 {process.pid}")
        out = process.communicate(timeout=600)[0]
        self.assertEqual(process.returncode, -9)
        self.assertIn("SESSION GONE", out)
        self.assertEqual(out.splitlines()[-1], "exit 12")

    def test_state_damaged_meanwhile(self):
        self.event(7, None, f"echo '{{' >'{self.state}'")
        self.ends(7, "damaged", "one", "hold", "70", "70")


class Wait(Turn):
    def test_free(self):
        self.turn(0, "one", "init")
        self.ends(0, "TURN FREE: run `take`", "two", "wait", "70", "70")
        self.assertEqual(self.load()["holder"], "")
        self.assertEqual(len(self.calls()), 1)

    def test_no_reading_is_spent_while_the_other_is_alive(self):
        self.held_by("one")
        self.event(10, "one", "release", "done")
        self.ends(0, "TURN FREE", "two", "wait", "70", "70")
        self.assertEqual([int(at) for at, _ in self.calls()], [START + 10 * MINUTE])

    def test_stale(self):
        self.held_by("one")
        self.ends(20, "take --after-crash", "two", "wait", "70", "70")
        self.assertEqual([int(at) for at, _ in self.calls()], [START + 20 * MINUTE])
        self.assertEqual(self.load()["holder"], "one")

    def test_at_a_limit(self):
        self.turn(0, "one", "init")
        for full in ("0.95 0.1", "0.1 0.95", "fail", "0.1 -"):
            with self.subTest(full):
                self.set("calls", "")
                self.set("readings", f"{full}\n{full}\n0.02 0.1")
                begin = self.clock()
                self.ends(0, "TURN FREE", "two", "wait", "70", "70")
                self.assertEqual([int(at) - begin for at, _ in self.calls()], [0, 15 * MINUTE, 30 * MINUTE])

    def test_taken_by_another_while_reading(self):
        self.turn(0, "one", "init")
        claude = os.path.join(self.fake, "bin", "claude")
        with open(claude) as f:
            body = f.read()
        taken = f'[ -e "$FAKE/taken" ] || CLAUDE_CONFIG_DIR=/nowhere/one "{SCRIPT}" take >"$FAKE/taken"\n'
        write(claude, body.replace("#!/bin/sh\n", f'#!/bin/sh\n(cd "{self.repo}" && {{ {taken} }})\n'), 0o755)
        self.ends(20, "TURN STALE", "two", "wait", "70", "70")

    def test_own_turn(self):
        self.held_by("one")
        self.ends(6, "THIS ACCOUNT HOLDS THE TURN", "one", "wait", "70", "70")
        self.assertEqual(self.calls(), [])

    def test_session_gone(self):
        self.held_by("one")
        session = subprocess.Popen([REAL["sleep"], "1000"])
        self.addCleanup(session.wait)
        self.addCleanup(session.kill)
        self.event(5, None, f"kill -9 {session.pid}")
        self.ends(12, "SESSION GONE", "two", "wait", "70", "70", watch=session.pid)


class State(Turn):
    COMMANDS = (("status",), ("take",), ("take", "--after-crash"), ("release", "x"), ("hold", "9", "9"),
                ("wait", "9", "9"))

    def test_missing(self):
        for command in self.COMMANDS:
            self.ends(7, "is missing", "one", *command)
        self.assertFalse(os.path.exists(self.state))

    def test_damaged(self):
        self.held_by("one")
        with open(self.state) as f:
            good = f.read()
        state = json.loads(good)
        bad = {"empty": "", "cut": good[:-10], "twice": good * 2, "a list": "[]", "null": "null"}
        for key, value in (("holder", None), ("hold", 1), ("note", "a\nb"), ("note", "a\x1b[2J"), ("since", "x"),
                           ("seen", -1), ("seen", 1.5), ("seen", None)):
            bad[f"{key}={value!r}"] = json.dumps({**state, key: value})
        for name, text in bad.items():
            for command in self.COMMANDS:
                with self.subTest(name, command=command[0]):
                    write(self.state, text)
                    self.turn(7, "one", *command)
                    with open(self.state) as f:
                        self.assertEqual(f.read(), text)
        self.assertEqual(self.calls(), [])

    def test_init_keeps_an_existing_state(self):
        self.held_by("one")
        before = self.load()
        self.turn(1, "two", "init")
        self.assertEqual(self.load(), before)

    def test_no_temporary_files_stay(self):
        self.held_by("one")
        self.turn(0, "one", "release", "x")
        self.assertEqual(sorted(os.listdir(os.path.dirname(self.state))), ["lock", "log", "turn.json"])


class Arguments(Turn):
    def test_refused(self):
        self.held_by("one")
        limits = [(), ("50",), ("50", "50", "50")]
        for bad in ("0", "101", "-1", "050", "5.5", "50%", "", "a", "1 2", "a[$(touch pwned)]"):
            limits += [(bad, "50"), ("50", bad)]
        cases = [(), ("nonsense",), ("status", "x"), ("init", "x"), ("take", "--force"),
                 ("take", "--after-crash", "x"), ("release",), ("release", "two", "words")]
        cases += [(command, *pair) for command in ("hold", "wait") for pair in limits]
        for case in cases:
            with self.subTest(case):
                self.ends(2, "manager-turn: ", "one", *case)
        self.assertFalse(os.path.exists(os.path.join(self.repo, "pwned")))
        self.assertEqual(self.calls(), [])

    def test_help_names_every_exit_code(self):
        out = self.turn(0, "one", "--help")
        for code in (0, 1, 2, 3, 4, 5, 6, 7, 10, 11, 12, 13, 14, 20):
            self.assertRegex(out, rf"(?m)^  {code} ")

    def test_outside_a_repository(self):
        self.turn(1, "one", "status", cwd=self.root)


if __name__ == "__main__":
    unittest.main()
