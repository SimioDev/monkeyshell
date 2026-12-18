import subprocess,os,sys,signal,shutil
from PIL import Image
OUT=__import__("os").environ.get("MOCK_OUT","docs/design/mockups")
import tempfile
SC=tempfile.mkdtemp(prefix="msmock-")
PROF=SC+"/chromeprof"
def render(name,theme=None,w=1280,h=800):
    html=f"{OUT}/{name}.html"
    suffix=f"-{theme}" if theme else ""
    png=f"{OUT}/{name}{suffix}.png"
    tmp=f"{SC}/{name}{suffix}.raw.png"
    url="file://"+html+("#"+theme if theme else "")
    shutil.rmtree(PROF,ignore_errors=True)
    p=subprocess.Popen(["nice","-n","19","google-chrome","--headless=new","--disable-gpu","--no-sandbox","--hide-scrollbars","--force-device-scale-factor=1",f"--user-data-dir={PROF}",f"--window-size={w},{h}","--virtual-time-budget=2000",f"--screenshot={tmp}",url],start_new_session=True,stdout=subprocess.DEVNULL,stderr=subprocess.DEVNULL)
    try: p.wait(timeout=60)
    except subprocess.TimeoutExpired: pass
    try: os.killpg(p.pid,signal.SIGKILL)
    except ProcessLookupError: pass
    shutil.rmtree(PROF,ignore_errors=True)
    im=Image.open(tmp).convert("RGB"); im=im.crop((0,0,w,h))
    im.save(png,optimize=True)
    os.remove(tmp); return png
if __name__=="__main__":
    print(render(sys.argv[1], sys.argv[2] if len(sys.argv)>2 else None))
