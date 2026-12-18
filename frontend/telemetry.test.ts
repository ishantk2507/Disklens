import {readings} from "./telemetry"
import assert from "node:assert/strict"
const device={number:0,bus:17}
const win={Number:0,BusType:"SATA",FriendlyName:"Example",HealthStatus:"Healthy",OperationalStatus:"Online",Wear:30,Temperature:45}
assert.equal(readings().label,"Unavailable")
assert.equal(readings(null,win).life,70)
assert.equal(readings({...device,number:1},win).life,undefined)
assert.equal(readings({...device,wear:0}).life,100)
assert.equal(readings({...device,wear:0,hours:400}).projection,undefined)
assert.equal(readings({...device,wear:20,hours:1000}).projection,4000)
assert.equal(readings({...device,wear:120}).life,0)
assert.equal(readings({...device,wear:100}).warning,true)
assert.equal(readings({...device,warning:6}).alerts.length,2)
assert.equal(readings({...device,warning:1,wear:50,hours:1000}).projection,undefined)
assert.equal(readings({...device,failure:true}).label,"Warning")
assert.equal(readings({...device,temperature:-32768}).temp,undefined)
assert.equal(readings({...device,temperature:35},win).temp,35)
assert.equal(readings({...device,wear:2}, {...win,HealthStatus:"Unhealthy"}).warning,true)
console.log("14 telemetry assertions passed")
