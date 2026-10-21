# Mutes (or reads) the per-app audio session of SplitSecond.exe; touches nothing else.
param([string]$Mode = 'mute')
Add-Type -TypeDefinition @'
using System; using System.Runtime.InteropServices; using System.Diagnostics;
[ComImport, Guid("BCDE0395-E52F-467C-8E3D-C4579291692E")] class MMDevEnum {}
[Guid("A95664D2-9614-4F35-A746-DE8DB63617E6"), InterfaceType(ComInterfaceType.InterfaceIsIUnknown)] interface IMMDeviceEnumerator { int EnumAudioEndpoints(int f,int s,out IntPtr d); int GetDefaultAudioEndpoint(int f,int r,out IMMDevice d); }
[Guid("D666063F-1587-4E43-81F1-B948E807363F"), InterfaceType(ComInterfaceType.InterfaceIsIUnknown)] interface IMMDevice { int Activate(ref Guid id,int ctx,IntPtr p,[MarshalAs(UnmanagedType.IUnknown)] out object o); }
[Guid("77AA99A0-1BD6-484F-8BC7-2C654C9A9B6F"), InterfaceType(ComInterfaceType.InterfaceIsIUnknown)] interface IAudioSessionManager2 { int a(); int b(); int GetSessionEnumerator(out IAudioSessionEnumerator e); }
[Guid("E2F5BB11-0570-40CA-ACDD-3AA01277DEE8"), InterfaceType(ComInterfaceType.InterfaceIsIUnknown)] interface IAudioSessionEnumerator { int GetCount(out int n); int GetSession(int i,out IAudioSessionControl2 s); }
[Guid("bfb7ff88-7239-4fc9-8fa2-07c950be9c6d"), InterfaceType(ComInterfaceType.InterfaceIsIUnknown)] interface IAudioSessionControl2 { int a();int b();int c();int d();int e();int f();int g();int h();int i();int j();int k();int GetProcessId(out uint pid); }
[Guid("87CE5498-68D6-44E5-9215-6DA47EF883D8"), InterfaceType(ComInterfaceType.InterfaceIsIUnknown)] interface ISimpleAudioVolume { int SetMasterVolume(float v, ref Guid c); int GetMasterVolume(out float v); int SetMute(bool m, ref Guid c); int GetMute(out bool m); }
public static class Mx { public static string Run(string name, bool mute, bool set) {
  var en = (IMMDeviceEnumerator)new MMDevEnum(); IMMDevice dev; if (en.GetDefaultAudioEndpoint(0,1,out dev)!=0) return "no device";
  object o; var g = typeof(IAudioSessionManager2).GUID; dev.Activate(ref g,23,IntPtr.Zero,out o); var m=(IAudioSessionManager2)o;
  IAudioSessionEnumerator e; m.GetSessionEnumerator(out e); int n; e.GetCount(out n); string r="sessions="+n; var ids=new System.Collections.Generic.HashSet<int>(); foreach(var p in Process.GetProcessesByName(name)) ids.Add(p.Id);
  for(int i=0;i<n;i++){ IAudioSessionControl2 c; e.GetSession(i,out c); uint pid; c.GetProcessId(out pid); if(!ids.Contains((int)pid)) continue; var v=(ISimpleAudioVolume)c; var z=Guid.Empty; if(set) v.SetMute(mute,ref z); bool cur; v.GetMute(out cur); float vol; v.GetMasterVolume(out vol); r+=" pid="+pid+" muted="+cur+" vol="+vol; }
  return r; } }
'@
[Mx]::Run('SplitSecond', ($Mode -eq 'mute'), ($Mode -ne 'read'))
