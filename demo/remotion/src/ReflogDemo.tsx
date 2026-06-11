import React from 'react';
import {
  AbsoluteFill,
  IFrame,
  Sequence,
  interpolate,
  spring,
  useCurrentFrame,
  useVideoConfig,
} from 'remotion';

const DEMO_URL = 'http://localhost:5173/?demo';
const BOARD_URL = 'http://localhost:5173/board?demo';
const LOG_URL = 'http://localhost:5173/?demo&tab=log';

const shellFont = '-apple-system, BlinkMacSystemFont, "Segoe UI", Helvetica, Arial, sans-serif';

const darkPanel: React.CSSProperties = {
  background: '#0d1117',
  color: '#e6edf3',
  fontFamily: shellFont,
};

const captionStyle: React.CSSProperties = {
  position: 'absolute',
  left: 96,
  right: 96,
  bottom: 42,
  padding: '18px 24px',
  borderRadius: 14,
  background: 'rgba(13, 17, 23, 0.86)',
  color: '#f0f6fc',
  fontSize: 30,
  lineHeight: 1.25,
  fontWeight: 650,
  textAlign: 'center',
  boxShadow: '0 10px 30px rgba(0, 0, 0, 0.22)',
};

function Caption({ children }: { children: React.ReactNode }) {
  const frame = useCurrentFrame();
  const opacity = interpolate(frame, [0, 12], [0, 1], { extrapolateRight: 'clamp' });
  return <div style={{ ...captionStyle, opacity }}>{children}</div>;
}

function TitleCard() {
  const frame = useCurrentFrame();
  const { fps } = useVideoConfig();
  const opacity = interpolate(frame, [0, 20], [0, 1], { extrapolateRight: 'clamp' });
  const scale = spring({ frame, fps, config: { damping: 14 } });

  return (
    <AbsoluteFill style={{ ...darkPanel, alignItems: 'center', display: 'flex', justifyContent: 'center' }}>
      <div style={{ opacity, transform: `scale(${scale})`, textAlign: 'center' }}>
        <div style={{ color: '#58a6ff', fontSize: 24, fontWeight: 700, letterSpacing: 3, textTransform: 'uppercase' }}>
          Reflog
        </div>
        <div style={{ fontSize: 72, fontWeight: 850, letterSpacing: -3, marginTop: 14 }}>
          Ship with context
        </div>
        <div style={{ color: '#8b949e', fontSize: 26, marginTop: 16 }}>
          PRs, builds, sessions, tasks, and local knowledge in one dashboard.
        </div>
      </div>
    </AbsoluteFill>
  );
}

function LivePage({ url, caption }: { url: string; caption: string }) {
  const frame = useCurrentFrame();
  const opacity = interpolate(frame, [0, 18], [0, 1], { extrapolateRight: 'clamp' });

  return (
    <AbsoluteFill style={{ background: '#ffffff', fontFamily: shellFont }}>
      <div style={{ height: '100%', opacity, width: '100%' }}>
        <IFrame src={url} style={{ border: 'none', height: '100%', width: '100%' }} />
      </div>
      <Caption>{caption}</Caption>
    </AbsoluteFill>
  );
}

function FeatureCard() {
  const frame = useCurrentFrame();
  const opacity = interpolate(frame, [0, 16], [0, 1], { extrapolateRight: 'clamp' });
  const y = interpolate(frame, [0, 20], [24, 0], { extrapolateRight: 'clamp' });

  return (
    <AbsoluteFill style={{ ...darkPanel, padding: 72 }}>
      <div style={{ color: '#8b949e', fontSize: 20, fontWeight: 700, letterSpacing: 2, textTransform: 'uppercase' }}>
        Local session KB
      </div>
      <div style={{ fontSize: 48, fontWeight: 800, letterSpacing: -1, marginTop: 12 }}>
        Turn saved session summaries into a repo-sorted knowledge base.
      </div>
      <div style={{ display: 'grid', gap: 18, gridTemplateColumns: '1fr 1fr 1fr', marginTop: 52, opacity, transform: `translateY(${y}px)` }}>
        <Metric value="168" label="sessions scanned" />
        <Metric value="73" label="checkpoints parsed" />
        <Metric value="7,191" label="facts indexed" />
      </div>
      <div style={{ background: '#161b22', border: '1px solid #30363d', borderRadius: 16, color: '#c9d1d9', fontSize: 24, marginTop: 42, padding: 28 }}>
        <div style={{ color: '#7ee787', fontFamily: 'Consolas, "SFMono-Regular", monospace' }}>
          python tools/session_kb.py
        </div>
        <div style={{ color: '#8b949e', fontSize: 20, marginTop: 14 }}>
          Writes Markdown, SQLite, a redaction report, and local tooling leads outside the repo.
        </div>
      </div>
      <Caption>The new local KB extractor skips raw transcripts and builds repo folders plus kb.sqlite from checkpoint summaries.</Caption>
    </AbsoluteFill>
  );
}

function Metric({ value, label }: { value: string; label: string }) {
  return (
    <div style={{ background: '#161b22', border: '1px solid #30363d', borderRadius: 18, padding: 26 }}>
      <div style={{ color: '#58a6ff', fontSize: 48, fontWeight: 850 }}>{value}</div>
      <div style={{ color: '#8b949e', fontSize: 20, marginTop: 8 }}>{label}</div>
    </div>
  );
}

function RenderCard() {
  return (
    <AbsoluteFill style={{ ...darkPanel, alignItems: 'center', display: 'flex', justifyContent: 'center', padding: 72 }}>
      <div style={{ maxWidth: 980, textAlign: 'center' }}>
        <div style={{ color: '#8b949e', fontSize: 20, fontWeight: 700, letterSpacing: 2, textTransform: 'uppercase' }}>
          Record it
        </div>
        <div style={{ fontSize: 52, fontWeight: 850, letterSpacing: -2, marginTop: 14 }}>
          Seed demo data, start the app, render the captioned video.
        </div>
        <div style={{ background: '#161b22', border: '1px solid #30363d', borderRadius: 18, color: '#c9d1d9', fontFamily: 'Consolas, "SFMono-Regular", monospace', fontSize: 24, lineHeight: 1.55, marginTop: 42, padding: 28, textAlign: 'left' }}>
          <div>python start_demo.py</div>
          <div>cd ui &amp;&amp; npm run dev</div>
          <div>cd demo/remotion &amp;&amp; npm run render</div>
        </div>
        <Caption>Remotion renders a repeatable 45-second MP4 with captions, using demo data instead of private workspace data.</Caption>
      </div>
    </AbsoluteFill>
  );
}

function OutroCard() {
  const frame = useCurrentFrame();
  const opacity = interpolate(frame, [0, 15], [0, 1], { extrapolateRight: 'clamp' });

  return (
    <AbsoluteFill style={{ ...darkPanel, alignItems: 'center', display: 'flex', justifyContent: 'center', opacity }}>
      <div style={{ textAlign: 'center' }}>
        <div style={{ color: '#7ee787', fontSize: 30, fontWeight: 800 }}>
          Reflog remembers the work.
        </div>
        <div style={{ color: '#8b949e', fontSize: 22, marginTop: 14 }}>
          Dashboard now. Local KB next.
        </div>
      </div>
    </AbsoluteFill>
  );
}

export const ReflogDemo: React.FC = () => {
  return (
    <AbsoluteFill>
      <Sequence from={0} durationInFrames={90}>
        <TitleCard />
      </Sequence>

      <Sequence from={90} durationInFrames={270}>
        <LivePage url={DEMO_URL} caption="Start on the dashboard: PRs, branches, builds, and current work stay visible together." />
      </Sequence>

      <Sequence from={360} durationInFrames={270}>
        <LivePage url={LOG_URL} caption="Open the activity log to see recent agent sessions alongside engineering events." />
      </Sequence>

      <Sequence from={630} durationInFrames={270}>
        <LivePage url={BOARD_URL} caption="Use the board to keep reviews, tasks, sessions, and release work moving." />
      </Sequence>

      <Sequence from={900} durationInFrames={270}>
        <FeatureCard />
      </Sequence>

      <Sequence from={1170} durationInFrames={120}>
        <RenderCard />
      </Sequence>

      <Sequence from={1290} durationInFrames={60}>
        <OutroCard />
      </Sequence>
    </AbsoluteFill>
  );
};
