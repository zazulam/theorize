"""Drive a real Jupyter kernel for the engine's Jupyter host test.

usage: jupyter_driver.py <workspace> <python package dir>
Reads notebook cells from stdin (separated by lines "#---"; a line "#END" ends a batch),
runs each in the kernel, prints one JSON line per cell with its outputs, then "BATCH DONE".
"""

import json
import os
import sys

from jupyter_client.manager import start_new_kernel

ws, pkg = sys.argv[1], sys.argv[2]
env = dict(os.environ, PYTHONPATH=pkg, THEORIZE_WORKSPACE=ws)
km, kc = start_new_kernel(kernel_name="python3", env=env, cwd=ws)
print("KERNEL READY", flush=True)
cell = []
try:
    for line in sys.stdin:
        line = line.rstrip("\n")
        if line in ("#---", "#END"):
            if cell:
                outs = []

                def hook(msg):
                    t = msg["msg_type"]
                    if t == "stream":
                        outs.append(msg["content"]["text"])
                    elif t == "error":
                        outs.append("ERROR " + msg["content"]["ename"] + ": " + msg["content"]["evalue"])
                    elif t == "execute_result":
                        outs.append(msg["content"]["data"].get("text/plain", ""))

                kc.execute_interactive("\n".join(cell), output_hook=hook, timeout=60)
                print(json.dumps({"code": cell[0], "out": "".join(outs)}), flush=True)
                cell = []
            if line == "#END":
                print("BATCH DONE", flush=True)
        else:
            cell.append(line)
finally:
    kc.stop_channels()
    km.shutdown_kernel(now=True)
