import './cubes.css'
import CubesDesk from "./components/CubesDesk.tsx";

const CubesPage = () => {

    return (
        <div className={'cubesPage'}>
            <div className="content">
                <CubesDesk></CubesDesk>
            </div>
        </div>
    );
};

export default CubesPage;