import { MotionConfig } from 'framer-motion'
import Navbar from './components/Navbar'
import Hero from './components/Hero'
import Sections from './components/Sections'
import './index.css'

function App() {
  return (
    // Visitors who ask their OS for less motion get fades instead of movement.
    <MotionConfig reducedMotion="user">
      <div className="w-full min-h-screen">
        <Navbar />
        <Hero />
        <Sections />
      </div>
    </MotionConfig>
  )
}

export default App
