const DOCS_BASE_URL = 'https://sfqy211.github.io/DeskRadio-Docs/docs/';

export const docsUrl = (page = '') => new URL(page, DOCS_BASE_URL).href;
