import { createApp } from "vue";
import App from "./App.vue";
import { onVueError, startReport } from "./report";
import { initTheme } from "./theme";
import "./styles.css";

initTheme();
startReport();
const app = createApp(App);
app.config.errorHandler = onVueError;
app.mount("#app");
