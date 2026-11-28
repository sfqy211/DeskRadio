const DOCS_BASE_URL = 'https://sfqy211.github.io/LiveLoom-Docs/deskradio/';

export const docsUrl = (page = '') => new URL(page, DOCS_BASE_URL).href;
