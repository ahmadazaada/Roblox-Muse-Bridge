using System;
using System.IO;
using System.Text;
using System.Threading;
using System.ComponentModel;
using System.Runtime.InteropServices;

// Owns a non-inheritable job handle. Children cannot outlive the job.
// stdin is exclusively the parent liveness channel; child stdin is NUL.
class JobRunner {
 [StructLayout(LayoutKind.Sequential)] struct Basic {
  public long PerProcessUserTimeLimit, PerJobUserTimeLimit;
  public uint LimitFlags; public UIntPtr MinimumWorkingSetSize, MaximumWorkingSetSize;
  public uint ActiveProcessLimit; public UIntPtr Affinity; public uint PriorityClass, SchedulingClass;
 }
 [StructLayout(LayoutKind.Sequential)] struct Io { public ulong a,b,c,d,e,f; }
 [StructLayout(LayoutKind.Sequential)] struct Extended {
  public Basic BasicLimitInformation; public Io IoInfo;
  public UIntPtr ProcessMemoryLimit, JobMemoryLimit, PeakProcessMemoryUsed, PeakJobMemoryUsed;
 }
 [StructLayout(LayoutKind.Sequential, CharSet=CharSet.Unicode)] struct Startup {
  public int cb; public string reserved, desktop, title;
  public uint x,y,xSize,ySize,xChars,yChars,fill,flags;
  public ushort show, reserved2; public IntPtr reservedPtr, input, output, error;
 }
 [StructLayout(LayoutKind.Sequential)] struct Proc { public IntPtr process, thread; public uint pid, tid; }
 [StructLayout(LayoutKind.Sequential)] struct Security { public int length; public IntPtr descriptor; public int inherit; }
 [DllImport("kernel32", SetLastError=true)] static extern IntPtr CreateJobObject(IntPtr a, string name);
 [DllImport("kernel32", SetLastError=true)] static extern bool SetInformationJobObject(IntPtr j,int cls,ref Extended info,uint len);
 [DllImport("kernel32", SetLastError=true)] static extern bool AssignProcessToJobObject(IntPtr j,IntPtr p);
 [DllImport("kernel32", SetLastError=true)] static extern bool TerminateJobObject(IntPtr j,uint code);
 [DllImport("kernel32", SetLastError=true)] static extern bool TerminateProcess(IntPtr p,uint code);
 [DllImport("kernel32", SetLastError=true,CharSet=CharSet.Unicode)] static extern bool CreateProcess(string app,StringBuilder cmd,IntPtr pa,IntPtr ta,bool inherit,uint flags,IntPtr env,string cwd,ref Startup si,out Proc pi);
 [DllImport("kernel32", SetLastError=true)] static extern IntPtr GetStdHandle(int n);
 [DllImport("kernel32", SetLastError=true)] static extern bool SetHandleInformation(IntPtr h,uint mask,uint flags);
 [DllImport("kernel32", SetLastError=true,CharSet=CharSet.Unicode)] static extern IntPtr CreateFile(string name,uint access,uint share,ref Security sa,uint creation,uint flags,IntPtr template);
 [DllImport("kernel32", SetLastError=true)] static extern uint ResumeThread(IntPtr t);
 [DllImport("kernel32", SetLastError=true)] static extern uint WaitForSingleObject(IntPtr h,uint ms);
 [DllImport("kernel32", SetLastError=true)] static extern bool GetExitCodeProcess(IntPtr p,out uint code);
 [DllImport("kernel32")] static extern bool CloseHandle(IntPtr h);
 static void Check(bool ok) { if(!ok) throw new Win32Exception(Marshal.GetLastWin32Error()); }
 static int Main() {
  IntPtr job=IntPtr.Zero, nul=IntPtr.Zero; Proc p=new Proc();
  try {
   string exe=Environment.GetEnvironmentVariable("RMB_JOB_EXE"), cmd=Environment.GetEnvironmentVariable("RMB_JOB_CMD");
   if(String.IsNullOrEmpty(exe)||String.IsNullOrEmpty(cmd)) throw new Exception("Missing launch configuration");
   Environment.SetEnvironmentVariable("RMB_JOB_EXE",null); Environment.SetEnvironmentVariable("RMB_JOB_CMD",null);
   job=CreateJobObject(IntPtr.Zero,null); Check(job!=IntPtr.Zero);
   Extended limits=new Extended(); limits.BasicLimitInformation.LimitFlags=0x2000;
   Check(SetInformationJobObject(job,9,ref limits,(uint)Marshal.SizeOf(typeof(Extended))));
   Security sa=new Security(); sa.length=Marshal.SizeOf(typeof(Security)); sa.inherit=1;
   nul=CreateFile("NUL",0x80000000,3,ref sa,3,0,IntPtr.Zero); Check(nul!=new IntPtr(-1));
   Startup si=new Startup(); si.cb=Marshal.SizeOf(typeof(Startup)); si.flags=0x100;
   si.input=nul; si.output=GetStdHandle(-11); si.error=GetStdHandle(-12);
   Check(SetHandleInformation(GetStdHandle(-10),1,0)); // never inherit control pipe
   Check(SetHandleInformation(si.output,1,1)); Check(SetHandleInformation(si.error,1,1));
   Check(CreateProcess(exe,new StringBuilder(cmd),IntPtr.Zero,IntPtr.Zero,true,0x08000004,IntPtr.Zero,null,ref si,out p));
   if(!AssignProcessToJobObject(job,p.process)) { int err=Marshal.GetLastWin32Error(); TerminateProcess(p.process,1); throw new Win32Exception(err); }
   IntPtr owned=job;
   Thread watch=new Thread(delegate() { try { using(Stream s=Console.OpenStandardInput()) { while(s.ReadByte()!=-1) {} } } catch {} TerminateJobObject(owned,1); });
   watch.IsBackground=true; watch.Start();
   Check(ResumeThread(p.thread)!=0xffffffff);
   Console.Error.WriteLine("RMB_JOB_READY");
   Check(WaitForSingleObject(p.process,0xffffffff)==0);
   uint code; Check(GetExitCodeProcess(p.process,out code));
   return unchecked((int)code);
  } catch(Exception e) { Console.Error.WriteLine("RMB_JOB_ERROR " + e.GetType().Name + " " + (e is Win32Exception ? ((Win32Exception)e).NativeErrorCode.ToString() : "")); return 1; }
  finally { if(job!=IntPtr.Zero) CloseHandle(job); if(p.thread!=IntPtr.Zero) CloseHandle(p.thread); if(p.process!=IntPtr.Zero) CloseHandle(p.process); if(nul!=IntPtr.Zero && nul!=new IntPtr(-1)) CloseHandle(nul); }
 }
}
