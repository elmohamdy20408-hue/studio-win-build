import {Config} from '@remotion/cli/config';
// Bound the encoder's frame buffers when Studio is open on a small machine.
Config.overrideFfmpegCommand(({args}) => [...args.slice(0,-1),'-threads','1','-filter_threads','1','-x264-params','threads=1:lookahead_threads=1:sync-lookahead=0:rc-lookahead=10',args[args.length-1]]);
