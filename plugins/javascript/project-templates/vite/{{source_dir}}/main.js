import { greet } from './greet.js';
import './style.css';

document.querySelector('#app').innerHTML = `
  <h1>${greet('{{project_name}}')}</h1>
`;
