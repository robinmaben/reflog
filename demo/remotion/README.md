# Reflog demo video

This Remotion project renders a 45-second captioned demo with synthetic Reflog data.

## Run

From the repo root:

```powershell
python start_demo.py
```

In a second terminal:

```powershell
Set-Location .\ui
npm run dev
```

In a third terminal:

```powershell
Set-Location .\demo\remotion
npm install
npm run render
```

The MP4 is written to `demo\remotion\out\demo.mp4`.

## Notes

- The video uses `?demo`, so it does not render private workspace data.
- Captions are burned into the video as Remotion overlays.
- `tools/session_kb.py` appears as a static feature card with aggregate counts.
