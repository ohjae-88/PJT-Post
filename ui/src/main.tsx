// 화면 모드를 가장 먼저 읽는다(기억해 둔 모드를 <html>에 붙인 뒤에 화면을 그린다). 이 줄을 맨 위에 둔다.
import { getMode, onModeChange } from './mode';
import { StrictMode, useSyncExternalStore } from 'react';
import { createRoot } from 'react-dom/client';
import { App as AntApp, ConfigProvider } from 'antd';
import koKR from 'antd/locale/ko_KR';
import dayjs from 'dayjs';
import 'dayjs/locale/ko';
import 'pretendard/dist/web/variable/pretendardvariable-dynamic-subset.css';
import './theme.css';
import './app.css';
import { darkTheme, lightTheme } from './antd-theme';
import { App } from './App';
import { installZoom } from './zoom';

dayjs.locale('ko');
installZoom();

const useMode = () => useSyncExternalStore((cb) => onModeChange(cb), getMode);

function Themed() {
  const mode = useMode();
  return (
    <ConfigProvider locale={koKR} theme={mode === 'dark' ? darkTheme : lightTheme}>
      <AntApp style={{ height: '100%' }}>
        <App />
      </AntApp>
    </ConfigProvider>
  );
}

createRoot(document.getElementById('root')!).render(
  <StrictMode>
    <Themed />
  </StrictMode>,
);
