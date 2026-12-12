"""Pose + person-mask tracker (MediaPipe PoseLandmarker heavy, free, CPU). Linux VM lane.

track(video) -> dict(lm [N,33,3 x,y,vis], masks [N,h,w] uint8, fps, W, H)
Landmarks are smoothed offline with a centred moving average (window 5) and
gaps in confidence are filled by holding the last good value. Results are
cached next to the video as <video>.track.npz.
"""
import os, sys
import numpy as np, cv2

MODEL = os.path.normpath(os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "..", "assets", "models", "pose_landmarker_heavy.task"))


def _smooth(a, win=5):
    k = np.ones(win) / win
    pad = win // 2
    out = np.empty_like(a)
    for idx in np.ndindex(a.shape[1:]):
        col = np.pad(a[(slice(None),) + idx], pad, mode="edge")
        out[(slice(None),) + idx] = np.convolve(col, k, mode="valid")
    return out


def track(video, cache=True, mask_scale=0.5):
    cp = video + ".track.npz"
    if cache and os.path.exists(cp) and os.path.getmtime(cp) >= os.path.getmtime(video):
        z = np.load(cp)
        return dict(lm=z["lm"], masks=z["masks"], fps=float(z["fps"]), W=int(z["W"]), H=int(z["H"]))
    import mediapipe as mp
    from mediapipe.tasks import python as mpp
    from mediapipe.tasks.python import vision
    opt = vision.PoseLandmarkerOptions(base_options=mpp.BaseOptions(model_asset_path=MODEL),
                                       running_mode=vision.RunningMode.VIDEO, output_segmentation_masks=True,
                                       min_pose_detection_confidence=0.4, min_tracking_confidence=0.4)
    pl = vision.PoseLandmarker.create_from_options(opt)
    cap = cv2.VideoCapture(video)
    fps = cap.get(cv2.CAP_PROP_FPS); W = int(cap.get(3)); H = int(cap.get(4))
    lms, masks = [], []
    i = 0
    last_lm = np.zeros((33, 3), np.float32); last_m = None
    while True:
        ok, f = cap.read()
        if not ok: break
        r = pl.detect_for_video(mp.Image(image_format=mp.ImageFormat.SRGB, data=cv2.cvtColor(f, cv2.COLOR_BGR2RGB)),
                                int(i * 1000 / fps))
        if r.pose_landmarks:
            last_lm = np.array([[p.x, p.y, p.visibility] for p in r.pose_landmarks[0]], np.float32)
            m = r.segmentation_masks[0].numpy_view()[:, :, 0]
            last_m = (cv2.resize(m, None, fx=mask_scale, fy=mask_scale, interpolation=cv2.INTER_AREA) * 255).astype(np.uint8)
        else:
            last_lm = last_lm.copy(); last_lm[:, 2] = 0
        lms.append(last_lm)
        masks.append(last_m if last_m is not None else np.zeros((int(H * mask_scale), int(W * mask_scale)), np.uint8))
        i += 1
    lm = np.stack(lms); lm[:, :, :2] = _smooth(lm[:, :, :2])
    masks = np.stack(masks)
    if cache:
        np.savez_compressed(cp, lm=lm, masks=masks, fps=fps, W=W, H=H)
    return dict(lm=lm, masks=masks, fps=fps, W=W, H=H)


if __name__ == "__main__":
    t = track(sys.argv[1], cache=False)
    print(t["lm"].shape, t["masks"].shape, t["fps"])
