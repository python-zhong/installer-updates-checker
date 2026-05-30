import { BrowserRouter, Routes, Route, Navigate } from "react-router-dom";
import Layout from "./components/Layout";
import Dashboard from "./views/Dashboard";
import ConfigEditor from "./views/ConfigEditor";
import ManageRepository from "./views/ManageRepository";
import SelectorExtractor from "./views/SelectorExtractor";

function App() {
    return (
        <BrowserRouter>
            <Layout>
                <Routes>
                    <Route path="/" element={<Dashboard />} />
                    <Route path="/config" element={<ConfigEditor />} />
                    <Route path="/manage" element={<ManageRepository />} />
                    <Route path="/selector" element={<SelectorExtractor />} />
                    <Route path="*" element={<Navigate to="/" replace />} />
                </Routes>
            </Layout>
        </BrowserRouter>
    );
}

export default App;
