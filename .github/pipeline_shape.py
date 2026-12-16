"""The automatic edit, on a clip of the shape the user shoots.

One call to pipeline.run - the same path the مونتاج أوتوماتيك button takes -
with captions off, then what the exported file actually is.
"""
import json
import subprocess
import sys
import time
from pathlib import Path

from pipeline_run import Api

source, location, installed, tag = sys.argv[1:5]
ffprobe = str(Path(installed) / 'ffprobe.exe')
folder = Path(location) / tag
folder.mkdir(parents=True, exist_ok=True)

api = Api()
started = time.perf_counter()
report = api.call('pipeline.run', source=source, location=str(folder),
                  width=1080, height=1920, look='concat.teal-orange', captions=False)
seconds = round(time.perf_counter() - started, 3)

film = report['output']
probe = json.loads(subprocess.check_output(
    [ffprobe, '-v', 'error', '-show_entries',
     'format=duration:stream=codec_type,codec_name,width,height,avg_frame_rate,channels',
     '-of', 'json', film], text=True))
out = Path('out')
out.mkdir(exist_ok=True)
result = {
    'tag': tag,
    'seconds': seconds,
    'minutesIn': report.get('minutesIn'),
    'minutesOut': report.get('minutesOut'),
    'width': report.get('width'),
    'height': report.get('height'),
    'project': report.get('project'),
    'output': film,
    'streams': [{k: s.get(k) for k in ('codec_type', 'codec_name', 'width', 'height',
                                       'avg_frame_rate', 'channels')} for s in probe['streams']],
    'outputSeconds': float(probe['format']['duration']),
}
(out / f'pipeline-{tag}.json').write_text(json.dumps(result, indent=2), encoding='utf-8')
print(json.dumps(result, indent=2))
