import React from 'react';
import { Composition } from 'remotion';
import { ReflogDemo } from './ReflogDemo';

export const RemotionRoot: React.FC = () => {
  return (
    <>
      <Composition
        id="ReflogDemo"
        component={ReflogDemo}
        durationInFrames={1350}    // 45 seconds at 30fps
        fps={30}
        width={1280}
        height={800}
      />
    </>
  );
};
