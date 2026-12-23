import '@fontsource-variable/inter/wght.css';
import './styles.css';

import { CSPProvider } from '@base-ui/react/csp-provider';
import { StrictMode } from 'react';
import { createRoot } from 'react-dom/client';
import { BrowserRouter } from 'react-router';

import { App } from './App';
import { startTheme } from './lib/theme';

const root = document.getElementById('root');
if (root === null) {
  throw new Error('The page has no #root element.');
}

startTheme();
createRoot(root).render(
  <StrictMode>
    <CSPProvider disableStyleElements>
      <BrowserRouter>
        <App />
      </BrowserRouter>
    </CSPProvider>
  </StrictMode>,
);
