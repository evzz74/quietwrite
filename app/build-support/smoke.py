import subprocess,time,ctypes as c,os
u=c.windll.user32;u.SetProcessDPIAware()
p=subprocess.Popen(['./QuietWrite.exe'],env=dict(os.environ,LOCALAPPDATA=os.path.abspath('target/smoke')))
try:
 handles=[];previews=[]
 @c.WINFUNCTYPE(c.c_bool,c.c_void_p,c.c_void_p)
 def cb(h,_):
  pid=c.c_ulong();h=c.c_void_p(h);u.GetWindowThreadProcessId(h,c.byref(pid))
  if pid.value==p.pid:
   b=c.create_unicode_buffer(256);u.GetWindowTextW(h,b,256);
   if "点击打开校对稿" in b.value: previews.append((h,b.value))
   if 'QuietWrite' in b.value:handles.append(h)
  return True
 time.sleep(2);u.EnumWindows(cb,0);h=handles[0];u.PostMessageW(h,16,0,0);time.sleep(.7);print('hidden',not u.IsWindowVisible(h),'alive',p.poll() is None);assert not u.IsWindowVisible(h) and p.poll() is None
 u.PostMessageW(h,0x8000+61,1,514);time.sleep(1);print('restored',u.IsWindowVisible(h),p.poll());u.EnumWindows(cb,0);assert u.IsWindowVisible(h)
 u.PostMessageW(h,16,0,0);time.sleep(.5)
 from ctypes.wintypes import POINT,MSG
 u.CreateWindowExW.restype=c.c_void_p
 parent=c.c_void_p(u.CreateWindowExW(8,'STATIC','Test',0x90000000,120,120,500,100,None,None,None,None))
 edit=c.c_void_p(u.CreateWindowExW(8,'EDIT','This is a a test of speling.',0x50800004,0,0,500,100,parent,None,None,None));assert edit.value
 old=POINT();u.GetCursorPos(c.byref(old));msg=MSG()
 def pump(t):
  end=time.time()+t
  while time.time()<end:
   while u.PeekMessageW(c.byref(msg),None,0,0,1):u.TranslateMessage(c.byref(msg));u.DispatchMessageW(c.byref(msg))
   time.sleep(.005)
 u.SetForegroundWindow(parent);u.SetFocus(edit);pump(.3);u.WindowFromPoint.restype=c.c_void_p
 assert u.WindowFromPoint(POINT(129,131))==edit.value and u.WindowFromPoint(POINT(440,131))==edit.value
 u.SetCursorPos(125,131);pump(.1);u.mouse_event(2,0,0,0,0)
 try:
  pump(.12);
  for x in range(125,441,15):u.SetCursorPos(x,131);pump(.02)
  pump(.18);pt=POINT();u.GetCursorPos(c.byref(pt));print(pt.x,pt.y,u.GetAsyncKeyState(1),u.GetForegroundWindow(),parent)
 finally:u.mouse_event(4,0,0,0,0);pump(.015);pump(.25);print("range",hex(u.SendMessageW(edit,176,0,0)));u.SetCursorPos(old.x,old.y)
 pump(4);u.EnumWindows(cb,0);u.DestroyWindow(parent);print('preview',previews);assert previews and '条建议' in previews[0][1]
 u.PostMessageW(previews[0][0],514,0,0);pump(.5);assert u.IsWindowVisible(h);print('opened')
finally:
 if p.poll() is None:p.terminate();p.wait()
