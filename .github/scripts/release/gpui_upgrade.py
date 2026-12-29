"""仅在临时 Windows 验收机上核对旧工作台及独立后台的实际退出状态。"""
import ctypes
from ctypes import wintypes
import os
from pathlib import Path
import time

import win32api
import win32con
import win32event
import win32gui
import win32process

get_prop = ctypes.windll.user32.GetPropW
get_prop.argtypes = (wintypes.HWND, wintypes.LPCWSTR)
get_prop.restype = wintypes.HANDLE


def hold_process(cleanup, pid, filename):
    rights = win32con.SYNCHRONIZE | win32con.PROCESS_QUERY_INFORMATION | win32con.PROCESS_VM_READ
    handle = win32api.OpenProcess(rights, False, pid)
    cleanup.callback(handle.Close)
    expected = Path(os.environ["GPUI_PREVIOUS_ROOT"]) / "app" / filename
    assert Path(win32process.GetModuleFileNameEx(handle, 0)).samefile(expected), "Unexpected process image"
    assert win32event.WaitForSingleObject(handle, 0) == win32event.WAIT_TIMEOUT, f"{filename} exited early"
    return handle


def windows_for(pid):
    windows = []

    def collect(hwnd, _):
        if win32process.GetWindowThreadProcessId(hwnd)[1] == pid:
            windows.append(hwnd)
        return True

    win32gui.EnumWindows(collect, None)
    return windows


def prepare_workspace(pid, handle, scenario):
    marker = r"Local\app.iywclaw.gpui.workspace." + os.environ["GPUI_PREVIOUS_PORT"]
    deadline = time.monotonic() + 45
    while time.monotonic() < deadline:
        if win32event.WaitForSingleObject(handle, 0) != win32event.WAIT_TIMEOUT:
            raise RuntimeError(f"Workspace exited before launch, code {win32process.GetExitCodeProcess(handle)}")
        windows = windows_for(pid)
        main = next((h for h in windows if get_prop(h, marker) == 1), None)
        tray = next((h for h in windows if win32gui.GetClassName(h) == "tray_icon_app"), None)
        if main and tray and win32gui.IsWindowVisible(main):
            break
        time.sleep(0.25)
    else:
        raise RuntimeError("0.1.433 did not create the marked workspace and tray host")
    print(f"GPUI 0.1.433: visible workspace PID {pid} with tray host", flush=True)
    if scenario == "visible":
        return
    # 复现旧向导给同一进程全部顶层窗口投递 WM_CLOSE 后再次运行向导的状态。
    for hwnd in windows:
        if win32gui.IsWindow(hwnd) and win32process.GetWindowThreadProcessId(hwnd)[1] == pid:
            win32gui.PostMessage(hwnd, win32con.WM_CLOSE, 0, 0)
    deadline = time.monotonic() + 12
    while win32gui.IsWindowVisible(main) or win32gui.IsWindow(tray):
        assert time.monotonic() < deadline, "Could not reproduce hidden workspace without tray host"
        time.sleep(0.2)
    assert main in windows_for(pid) and get_prop(main, marker) == 1, "Lost the workspace window"
    print(f"GPUI 0.1.433: hidden workspace PID {pid}, tray host gone", flush=True)


def prepare_previous(cleanup, scenario):
    assert os.environ["RUNNER_ENVIRONMENT"] == "github-hosted"
    service = hold_process(cleanup, int(os.environ["GPUI_PREVIOUS_PID"]), "iyw-claw-server.exe")
    processes = {"service": service}
    if scenario in ("visible", "hidden"):
        pid = int(os.environ["GPUI_PREVIOUS_DESKTOP"])
        processes["workspace"] = hold_process(cleanup, pid, "iyw-gpui-desktop.exe")
        prepare_workspace(pid, processes["workspace"], scenario)
    return processes


def check_exit(processes):
    for name, handle in processes.items():
        assert win32event.WaitForSingleObject(handle, 0) == win32event.WAIT_OBJECT_0, f"Old {name} still running"
        code = win32process.GetExitCodeProcess(handle)
        assert code == 0, f"Old {name} exited with code {code}"
        print(f"PASS GPUI 0.1.433: {name} exit 0")
