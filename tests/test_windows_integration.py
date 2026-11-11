"""Integration tests against real Windows, in child processes.

These are the tests that can fail when Windows behaves differently from what the code assumes.
They run on a Windows desktop session (a developer machine or a GitHub `windows-latest` runner)
and are skipped elsewhere. They create a real, invisible full-screen window for about two seconds,
but send no mouse or keyboard input.

What they do NOT prove: that a physical click lands in the app underneath. That needs a person at a
desktop; see the manual checklist in docs/development.md.
"""

import json
import os
import subprocess
import sys
import time
import uuid
from pathlib import Path

import pytest

from screen_draw import windows

ROOT = Path(__file__).resolve().parent.parent
PROBES = Path(__file__).resolve().parent / "probes"

pytestmark = pytest.mark.skipif(not windows.IS_WINDOWS, reason="Windows only")


def run_probe(script: str, *args: str, real_platform: bool, timeout=60) -> subprocess.CompletedProcess:
    env = dict(os.environ, PYTHONPATH=str(ROOT))
    if real_platform:
        env.pop("QT_QPA_PLATFORM", None)  # use the real "windows" platform plugin
    return subprocess.run(
        [sys.executable, str(PROBES / script), *args],
        env=env,
        capture_output=True,
        text=True,
        timeout=timeout,
    )


@pytest.mark.windows_desktop
def test_click_through_style_and_hit_testing_follow_the_mode():
    proc = run_probe("desktop_probe.py", real_platform=True)
    assert proc.returncode == 0, proc.stderr
    results = json.loads(proc.stdout.strip().splitlines()[-1])
    assert [r["drawing"] for r in results] == [False, True, False, True, False]
    for r in results:
        assert r["visible"]
        assert r["style_layered"], "overlay must stay a layered window"
        # Draw mode: Windows must hit-test the overlay. Click-through: it must skip it.
        assert r["style_transparent"] is (not r["drawing"]), r
        assert r["overlay_is_hit"] is r["drawing"], r


def test_only_one_process_can_hold_the_instance_lock():
    key = f"screen-draw-it-{uuid.uuid4().hex}"
    holder = subprocess.Popen(
        [sys.executable, str(PROBES / "instance_probe.py"), key, "6"],
        env=dict(os.environ, PYTHONPATH=str(ROOT)),
        stdout=subprocess.PIPE,
        text=True,
    )
    try:
        assert holder.stdout.readline().strip() == "acquired"
        challenger = run_probe("instance_probe.py", key, "0", real_platform=False)
        assert challenger.stdout.strip() == "refused", challenger.stderr
    finally:
        holder.wait(timeout=30)

    # With the first copy gone the lock is free again.
    time.sleep(0.3)
    after = run_probe("instance_probe.py", key, "0", real_platform=False)
    assert after.stdout.strip() == "acquired", after.stderr
