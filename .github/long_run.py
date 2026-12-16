"""The automatic edit on a long file: time, memory, and what came out.

One call to pipeline.run - the path the مونتاج أوتوماتيك button takes - with
captions off, on a clip of whatever length it is given, and then the file it
wrote, read back with ffprobe and decoded end to end to prove it is not
truncated or corrupt.
"""
import json
import subprocess
import sys
import time
from pathlib import Path

from pipeline_run import Api

source, location, installed, tag = sys.argv[1:5]
ffprobe = str(Path(installed) / 'ffprobe.exe')
ffmpeg = str(Path(installed) / 'ffmpeg.exe')
folder = Path(location) / tag
folder.mkdir(parents=True, exist_ok=True)

api = Api()
# A long file takes longer than the default hour to cut and export.
api.sock.settimeout(21600)
started = time.perf_counter()
report = api.call('pipeline.run', source=source, location=str(folder),
                  width=1080, height=1920, look='concat.teal-orange', captions=False)
seconds = round(time.perf_counter() - started, 3)

film = report['output']
probe = json.loads(subprocess.check_output(
    [ffprobe, '-v', 'error', '-show_entries',
     'format=duration:stream=codec_type,codec_name,width,height,avg_frame_rate,channels',
     '-of', 'json', film], text=True))

# Every frame decoded, once: a file that was cut short or written wrong fails
# here rather than in someone's player.
decode = subprocess.run([ffmpeg, '-v', 'error', '-i', film, '-f', 'null', '-'],
                        capture_output=True, text=True)
report_file = Path(report['report'])
own = json.loads(report_file.read_text(encoding='utf-8')) if report_file.exists() else {}

out = Path('out')
out.mkdir(exist_ok=True)
result = {
    'tag': tag,
    'seconds': seconds,
    'minutesIn': report.get('minutesIn'),
    'minutesOut': report.get('minutesOut'),
    'width': report.get('width'),
    'height': report.get('height'),
    'pipelineReport': own,
    'streams': [{k: s.get(k) for k in ('codec_type', 'codec_name', 'width', 'height',
                                       'avg_frame_rate', 'channels')} for s in probe['streams']],
    'outputSeconds': float(probe['format']['duration']),
    'decodeExit': decode.returncode,
    'decodeErrors': decode.stderr.strip().splitlines()[:5],
}
(out / f'long-{tag}.json').write_text(json.dumps(result, indent=2), encoding='utf-8')
print(json.dumps(result, indent=2))
