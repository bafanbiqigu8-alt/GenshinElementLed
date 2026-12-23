using System.Diagnostics;
using System.Reflection;
using System.Runtime.InteropServices;
using System.Text;
using System.Text.Json;
using Snap.Hutao.Remastered.API.Annotation;
using Snap.Hutao.Remastered.API.Model;
using Snap.Hutao.Remastered.API.Setting;
using Snap.Hutao.Remastered.Service.Plugin;

namespace GenshinElementLed;

/// <summary>
/// 胡桃工具箱插件入口：负责把 inject\GenshinElementLedHook.dll 送进原神进程。
/// 注入后的原生 DLL 会在游戏进程内抓取右侧队伍栏画面，通过共享内存交给灯控程序。
/// </summary>
[PluginMain]
public sealed class ElementLedPlugin : HutaoPlugin
{
    private const string InjectorFileName = "GenshinElementLedHook.dll";
    private const string InjectorFolderName = "inject";
    private static readonly string[] GameProcessNames = ["YuanShen", "GenshinImpact"];

    private readonly object _gate = new();
    private readonly HashSet<int> _attemptedPids = [];
    private IPluginService? _pluginService;
    private PluginSetting<bool>? _autoInjectSetting;
    private Thread? _supervisor;
    private volatile bool _running;
    private string? _pluginDirectory;

    private static string PluginLogPath
    {
        get
        {
            string dataDir = Path.Combine(
                Environment.GetFolderPath(Environment.SpecialFolder.LocalApplicationData),
                "SnapHutaoRemastered");
            return Path.Combine(dataDir, "GenshinElementLed.plugin.log");
        }
    }

    public static void Log(string message)
    {
        try
        {
            string path = PluginLogPath;
            Directory.CreateDirectory(Path.GetDirectoryName(path)!);
            string line = $"[{DateTime.Now:yyyy-MM-dd HH:mm:ss.fff}] [pid {Environment.ProcessId}] {message}{Environment.NewLine}";
            File.AppendAllText(path, line, Encoding.UTF8);
        }
        catch
        {
            // 日志失败不影响插件主流程
        }
    }

    public override void OnInstall()
    {
        Log($"OnInstall: {Manifest?.Id} v{Manifest?.Version}");
    }

    public override void OnLoad(PluginContext context)
    {
        try
        {
            _pluginService = context.PluginService;
            _pluginDirectory = context.PluginService.GetPluginPath(Manifest.Id);
            Log($"OnLoad: id={Manifest?.Id} name={Manifest?.Name} version={Manifest?.Version} dir={_pluginDirectory}");

            // 插件设置页可见的开关
            _autoInjectSetting = new PluginSetting<bool>(context.PluginService, "AutoInject", true);
            _autoInjectSetting.Register(Manifest.Id, "原神运行但未经胡桃启动时，尝试自动把灯效模块注入游戏进程");
        }
        catch (Exception ex)
        {
            Log($"OnLoad 异常: {ex}");
        }
    }

    public override void OnEnable()
    {
        Log("OnEnable");
        _running = true;
        _supervisor = new Thread(SupervisorLoop)
        {
            IsBackground = true,
            Name = "GenshinElementLed.Supervisor",
        };
        _supervisor.Start();
    }

    public override void OnDisable()
    {
        Log("OnDisable");
        _running = false;
        Thread? t = _supervisor;
        _supervisor = null;
        try
        {
            t?.Join(TimeSpan.FromSeconds(2));
        }
        catch
        {
            // ignore
        }
    }

    public override void OnUninstall()
    {
        Log("OnUninstall");
        _running = false;
    }

    private void SupervisorLoop()
    {
        bool first = true;
        while (_running)
        {
            try
            {
                WriteStatus(first);
                first = false;
                if (_autoInjectSetting?.Value ?? true)
                {
                    TryInjectRunningGames();
                }
            }
            catch (Exception ex)
            {
                Log($"Supervisor 异常: {ex.Message}");
            }

            for (int i = 0; i < 10 && _running; i++)
            {
                Thread.Sleep(100);
            }
        }
    }

    private string? ResolveInjectorPath()
    {
        string? dir = _pluginDirectory;
        if (string.IsNullOrEmpty(dir) && _pluginService is not null)
        {
            try
            {
                dir = _pluginService.GetPluginPath(Manifest.Id);
            }
            catch
            {
                // ignore
            }
        }

        if (string.IsNullOrEmpty(dir))
        {
            return null;
        }

        string path = Path.Combine(dir, InjectorFolderName, InjectorFileName);
        return File.Exists(path) ? path : null;
    }

    private void TryInjectRunningGames()
    {
        string? injectorPath = ResolveInjectorPath();
        if (injectorPath is null)
        {
            return;
        }

        foreach (string name in GameProcessNames)
        {
            Process[] processes;
            try
            {
                processes = Process.GetProcessesByName(name);
            }
            catch
            {
                continue;
            }

            foreach (Process process in processes)
            {
                int pid = process.Id;
                try
                {
                    lock (_gate)
                    {
                        if (_attemptedPids.Contains(pid))
                        {
                            continue;
                        }
                        _attemptedPids.Add(pid);
                    }

                    // 进程退出后允许同 PID 复用（极少见），每次循环也会清理不存在的 PID
                    string result = RemoteInjector.Inject(pid, injectorPath, out int win32Error);
                    Log(result == "ok"
                        ? $"已向 {name}.exe (pid {pid}) 注入 {Path.GetFileName(injectorPath)}"
                        : $"注入 {name}.exe (pid {pid}) 失败: {result} (win32={win32Error})");
                }
                finally
                {
                    process.Dispose();
                }
            }
        }

        // 清理已退出进程的 PID 记录
        lock (_gate)
        {
            if (_attemptedPids.Count > 0)
            {
                List<int> dead = [];
                foreach (int pid in _attemptedPids)
                {
                    try
                    {
                        using Process p = Process.GetProcessById(pid);
                        if (p.HasExited)
                        {
                            dead.Add(pid);
                        }
                    }
                    catch
                    {
                        dead.Add(pid);
                    }
                }
                foreach (int pid in dead)
                {
                    _attemptedPids.Remove(pid);
                }
            }
        }
    }

    /// <summary>写一份状态文件，方便灯控程序/用户排查插件是否被胡桃加载。</summary>
    private void WriteStatus(bool verbose)
    {
        try
        {
            string? injectorPath = ResolveInjectorPath();
            var status = new
            {
                pid = Environment.ProcessId,
                updatedAt = DateTimeOffset.Now.ToString("yyyy-MM-dd HH:mm:ss.fff zzz"),
                pluginId = Manifest?.Id,
                pluginName = Manifest?.Name,
                version = Manifest?.Version?.ToString(),
                pluginDirectory = _pluginDirectory,
                injectorPath,
                injectorExists = injectorPath is not null,
                autoInject = _autoInjectSetting?.Value,
                enabled = IsEnabled,
            };
            string dataDir = Path.Combine(
                Environment.GetFolderPath(Environment.SpecialFolder.LocalApplicationData),
                "SnapHutaoRemastered");
            Directory.CreateDirectory(dataDir);
            string statusPath = Path.Combine(dataDir, "GenshinElementLed.status.json");
            File.WriteAllText(statusPath, JsonSerializer.Serialize(status, new JsonSerializerOptions { WriteIndented = true }), Encoding.UTF8);
            if (verbose)
            {
                Log($"状态文件已写入: {statusPath} injector={injectorPath ?? "<missing>"}");
            }
        }
        catch (Exception ex)
        {
            if (verbose)
            {
                Log($"写状态文件失败: {ex.Message}");
            }
        }
    }
}

/// <summary>最小化的远程线程注入器（OpenProcess + VirtualAllocEx + CreateRemoteThread LoadLibraryW）。</summary>
internal static class RemoteInjector
{
    private const uint ProcessAllAccess = 0x001F0FFF;
    private const uint MemCommit = 0x00001000;
    private const uint MemReserve = 0x00002000;
    private const uint MemRelease = 0x00008000;
    private const uint PageReadWrite = 0x04;
    private const uint WaitObject0 = 0;

    [DllImport("kernel32.dll", SetLastError = true)]
    private static extern IntPtr OpenProcess(uint desiredAccess, bool inheritHandle, int processId);

    [DllImport("kernel32.dll", SetLastError = true)]
    private static extern IntPtr VirtualAllocEx(IntPtr process, IntPtr address, UIntPtr size, uint allocationType, uint protect);

    [DllImport("kernel32.dll", SetLastError = true)]
    private static extern bool VirtualFreeEx(IntPtr process, IntPtr address, UIntPtr size, uint freeType);

    [DllImport("kernel32.dll", SetLastError = true)]
    private static extern bool WriteProcessMemory(IntPtr process, IntPtr baseAddress, byte[] buffer, UIntPtr size, out UIntPtr written);

    [DllImport("kernel32.dll", SetLastError = true)]
    private static extern IntPtr CreateRemoteThread(IntPtr process, IntPtr attributes, UIntPtr stackSize, IntPtr startAddress, IntPtr parameter, uint creationFlags, out uint threadId);

    [DllImport("kernel32.dll", SetLastError = true)]
    private static extern uint WaitForSingleObject(IntPtr handle, uint milliseconds);

    [DllImport("kernel32.dll", SetLastError = true)]
    private static extern bool GetExitCodeThread(IntPtr thread, out uint exitCode);

    [DllImport("kernel32.dll", SetLastError = true)]
    private static extern bool CloseHandle(IntPtr handle);

    [DllImport("kernel32.dll", CharSet = CharSet.Unicode, SetLastError = true)]
    private static extern IntPtr GetModuleHandleW(string moduleName);

    [DllImport("kernel32.dll", CharSet = CharSet.Unicode, SetLastError = true)]
    private static extern IntPtr LoadLibraryW(string fileName);

    private static IntPtr GetRemoteLoadLibraryAddress(out string moduleName)
    {
        // kernel32 在各进程中的加载基址一致（ASLR 共享），本地 LoadLibraryW 地址可直接用于远程线程
        IntPtr local = GetProcAddress(GetModuleHandleW("kernel32.dll"), "LoadLibraryW");
        moduleName = "kernel32.dll!LoadLibraryW";
        return local;
    }

    [DllImport("kernel32.dll", CharSet = CharSet.Ansi, SetLastError = true)]
    private static extern IntPtr GetProcAddress(IntPtr module, string procName);

    public static string Inject(int pid, string dllPath, out int win32Error)
    {
        win32Error = 0;
        if (IntPtr.Size != 8)
        {
            return "injector-not-x64";
        }

        IntPtr process = OpenProcess(ProcessAllAccess, false, pid);
        if (process == IntPtr.Zero)
        {
            win32Error = Marshal.GetLastWin32Error();
            return "OpenProcess 失败（游戏受 HoYoKProtect 保护时必然如此，请改用胡桃启动游戏）";
        }

        IntPtr remoteMemory = IntPtr.Zero;
        IntPtr remoteThread = IntPtr.Zero;
        try
        {
            byte[] pathBytes = Encoding.Unicode.GetBytes(dllPath + "\0");
            remoteMemory = VirtualAllocEx(process, IntPtr.Zero, (UIntPtr)pathBytes.Length, MemCommit | MemReserve, PageReadWrite);
            if (remoteMemory == IntPtr.Zero)
            {
                win32Error = Marshal.GetLastWin32Error();
                return "VirtualAllocEx 失败";
            }

            if (!WriteProcessMemory(process, remoteMemory, pathBytes, (UIntPtr)pathBytes.Length, out _))
            {
                win32Error = Marshal.GetLastWin32Error();
                return "WriteProcessMemory 失败";
            }

            IntPtr loadLibrary = GetRemoteLoadLibraryAddress(out _);
            if (loadLibrary == IntPtr.Zero)
            {
                win32Error = Marshal.GetLastWin32Error();
                return "找不到 LoadLibraryW";
            }

            remoteThread = CreateRemoteThread(process, IntPtr.Zero, UIntPtr.Zero, loadLibrary, remoteMemory, 0, out _);
            if (remoteThread == IntPtr.Zero)
            {
                win32Error = Marshal.GetLastWin32Error();
                return "CreateRemoteThread 失败";
            }

            uint wait = WaitForSingleObject(remoteThread, 5000);
            if (wait != WaitObject0)
            {
                win32Error = Marshal.GetLastWin32Error();
                return "等待远程线程超时";
            }

            if (GetExitCodeThread(remoteThread, out uint exitCode) && exitCode == 0)
            {
                win32Error = Marshal.GetLastWin32Error();
                return "远程 LoadLibraryW 返回 0（DLL 加载失败）";
            }

            return "ok";
        }
        finally
        {
            if (remoteThread != IntPtr.Zero)
            {
                CloseHandle(remoteThread);
            }
            if (remoteMemory != IntPtr.Zero)
            {
                VirtualFreeEx(process, remoteMemory, UIntPtr.Zero, MemRelease);
            }
            CloseHandle(process);
        }
    }
}