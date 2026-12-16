using System;
using System.Text;
using System.Collections.Generic;
using System.Runtime.InteropServices;

public class Win
{
    [DllImport("user32.dll")] public static extern bool EnumWindows(EnumProc f, IntPtr p);
    public delegate bool EnumProc(IntPtr h, IntPtr p);
    [DllImport("user32.dll")] public static extern int GetWindowTextW(IntPtr h, StringBuilder s, int n);
    [DllImport("user32.dll")] public static extern int GetClassNameW(IntPtr h, StringBuilder s, int n);
    [DllImport("user32.dll")] public static extern uint GetWindowThreadProcessId(IntPtr h, out uint pid);
    [DllImport("user32.dll")] public static extern bool IsWindowVisible(IntPtr h);
    [DllImport("user32.dll")] public static extern IntPtr GetWindow(IntPtr h, uint c);

    public static List<string> For(uint want)
    {
        var rows = new List<string>();
        EnumWindows((h, p) =>
        {
            uint pid;
            GetWindowThreadProcessId(h, out pid);
            if (pid == want)
            {
                var t = new StringBuilder(512);
                GetWindowTextW(h, t, 512);
                var c = new StringBuilder(256);
                GetClassNameW(h, c, 256);
                rows.Add(string.Format("0x{0:X} visible={1} owner=0x{2:X} class={3} title=[{4}]",
                    h.ToInt64(), IsWindowVisible(h), GetWindow(h, 4).ToInt64(), c, t));
            }
            return true;
        }, IntPtr.Zero);
        return rows;
    }
}
