// antd(v5·v6)를 쓰는 프로젝트용. theme.css의 토큰과 같은 값이다(한쪽을 바꾸면 다른 쪽도 바꾼다).
// 쓰는 법:
//   import { ConfigProvider } from 'antd';
//   import { lightTheme, darkTheme } from './antd-theme';
//   <ConfigProvider theme={mode === 'dark' ? darkTheme : lightTheme}> ... </ConfigProvider>
import { theme } from 'antd';
import type { MappingAlgorithm, ThemeConfig } from 'antd';

export const FONT = "'Pretendard Variable', Pretendard, 'Malgun Gothic', sans-serif";

/** 밝은 화면(라이트 미니멀): 흰 카드, 차콜 주 단추, 골드는 선택 표시에만. */
export const lightTheme: ThemeConfig = {
  token: {
    colorPrimary: '#1f1f1f',
    colorLink: '#8a6a32',
    colorInfo: '#8a6a32',
    colorError: '#c8372d',
    colorSuccess: '#3f6b4f',
    colorText: '#1f1f1f',
    colorTextSecondary: '#6b6660',
    colorBorder: '#ddd6cb',
    colorBorderSecondary: '#ece8e0',
    colorBgLayout: '#fafaf8',
    borderRadius: 6,
    fontFamily: FONT,
    fontSize: 13,
  },
  components: {
    Table: { headerBg: '#faf8f4', headerColor: '#6b6660', rowHoverBg: '#faf6ef', rowSelectedBg: '#f6f0e7', rowSelectedHoverBg: '#f2e9db', borderColor: '#f0ece5', cellPaddingBlockSM: 8 },
    Tabs: { inkBarColor: '#c8a46a', itemSelectedColor: '#1f1f1f', itemHoverColor: '#8a6a32' },
    Button: { primaryShadow: 'none' },
  },
};

// antd의 어두운 계산법은 준 색을 바탕과 섞어 바꾼다(골드 #c8a46a → #ad8e5d). 회사 색·뜻 색은 준 값 그대로 쓰게 되돌린다.
const keepGiven: MappingAlgorithm = (seed, map) => ({
  ...(map ?? theme.darkAlgorithm(seed)),
  colorPrimary: seed.colorPrimary,
  colorPrimaryText: seed.colorPrimary,
  colorInfo: seed.colorInfo,
  colorInfoText: seed.colorInfo,
  colorError: seed.colorError,
  colorErrorText: seed.colorError,
  colorSuccess: seed.colorSuccess,
  colorSuccessText: seed.colorSuccess,
  colorLink: seed.colorLink,
});

// 어두운 바탕에서는 그림자가 안 보인다. 떠 있는 것(창, 펼친 목록, 알림)은 가는 선 + 짙은 그림자.
const DARK_SHADOW = '0 0 0 1px #48433f, 0 6px 16px 0 rgba(0, 0, 0, 0.36), 0 9px 28px 8px rgba(0, 0, 0, 0.24)';

/** 어두운 화면: 차콜 바탕, 아이보리 글자, 골드 강조·주 단추(그 위 글자는 차콜). 대비는 직접 계산해 맞춤(글자 4.5 이상, 테두리 3 이상). */
export const darkTheme: ThemeConfig = {
  algorithm: [theme.darkAlgorithm, keepGiven],
  token: {
    colorPrimary: '#c8a46a',
    colorLink: '#c8a46a',
    colorInfo: '#c8a46a',
    colorError: '#ec8379',
    colorSuccess: '#86bd9a',
    colorBgBase: '#1f1f1f',
    colorTextBase: '#f7f5f0',
    colorBgLayout: '#1f1f1f',
    colorBgContainer: '#272625',
    colorBgElevated: '#2b2928',
    colorText: '#f7f5f0',
    colorTextSecondary: '#b9b0aa',
    colorTextTertiary: '#a09a94',
    colorTextPlaceholder: '#948f8a',
    colorBorder: '#888888',
    colorBorderSecondary: '#3b3734',
    colorPrimaryHover: '#d4b88c',
    colorPrimaryActive: '#b49461',
    colorPrimaryTextHover: '#d4b88c',
    colorPrimaryTextActive: '#b49461',
    colorPrimaryBorder: '#c8a46a',
    colorPrimaryBorderHover: '#d4b88c',
    colorLinkHover: '#d4b88c',
    colorLinkActive: '#b49461',
    colorErrorActive: '#d87b71',
    colorErrorBorderHover: '#e3a198',
    colorErrorTextActive: '#d87b71',
    controlOutline: 'rgba(200, 164, 106, 0.6)',
    colorErrorOutline: 'rgba(236, 131, 121, 0.6)',
    red: '#ec8379',
    green: '#86bd9a',
    blue: '#8ab0e6',
    colorPrimaryBg: '#3a352d',
    colorPrimaryBgHover: '#443d31',
    colorTextLightSolid: '#1f1f1f',
    colorBgSpotlight: '#e9dcd8',
    boxShadow: DARK_SHADOW,
    boxShadowSecondary: DARK_SHADOW,
    borderRadius: 6,
    fontFamily: FONT,
    fontSize: 13,
  },
  components: {
    Table: { headerBg: '#2f2c29', headerColor: '#b9b0aa', rowHoverBg: '#35322e', borderColor: '#322f2d', cellPaddingBlockSM: 8 },
    Tabs: { inkBarColor: '#c8a46a', itemSelectedColor: '#f7f5f0', itemHoverColor: '#d4b88c' },
    Button: { primaryShadow: 'none' },
  },
};

/* antd를 어두운 화면에서 쓸 때 theme.css에 함께 넣는 고침(antd가 흰색으로 굳혀 그리는 표시가 골드 바탕 위에서 안 보임):
:root[data-theme='dark'] .ant-checkbox-checked:not(.ant-checkbox-disabled)::after { border-color: #1f1f1f; }
:root[data-theme='dark'] .ant-radio-checked:not(.ant-radio-disabled)::after { background-color: #1f1f1f; }
:root[data-theme='dark'] .ant-switch.ant-switch-checked .ant-switch-handle::before { background-color: #1f1f1f; }
:root[data-theme='dark'] .ant-popover .ant-popover-container { box-shadow: 0 0 0 1px #48433f, 0 6px 16px 0 rgba(0,0,0,.36), 0 9px 28px 8px rgba(0,0,0,.24); }
.ant-table-summary td { font-weight: 600; background: var(--tint); }
*/
