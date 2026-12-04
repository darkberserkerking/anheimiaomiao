import React from 'react';
import ReactDOM from 'react-dom/client';
import CssBaseline from '@mui/material/CssBaseline';
import { createTheme, ThemeProvider } from '@mui/material/styles';
import App from './App';
import './index.css';

const theme = createTheme({
  palette: {
    mode: 'light',
    primary: { main: '#5E6AD2' },
    background: { default: '#ECEEF1', paper: '#F7F8FA' },
    text: { primary: '#1F2329', secondary: '#6F7478' },
    divider: '#D6DAE6',
  },
  typography: {
    fontFamily: 'system-ui, "Microsoft YaHei", "PingFang SC", sans-serif',
  },
  shape: { borderRadius: 10 },
});

const rootElement = document.getElementById('root');
if (!rootElement) {
  throw new Error('root element is missing');
}

ReactDOM.createRoot(rootElement).render(
  <React.StrictMode>
    <ThemeProvider theme={theme}>
      <CssBaseline />
      <App />
    </ThemeProvider>
  </React.StrictMode>,
);
