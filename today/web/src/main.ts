import { mount } from 'svelte';
import './styles/themes.css';
import './styles/tokens.css';
import './styles/base.css';
import App from './App.svelte';

window.applyLook(); // the palette's colours exist now: the browser bar takes them
mount(App, { target: document.getElementById('app')! });
