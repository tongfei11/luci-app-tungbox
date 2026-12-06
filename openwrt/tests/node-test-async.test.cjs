const {test}=require('node:test');
const assert=require('node:assert/strict');
const fs=require('node:fs');
const path=require('node:path');
const source=fs.readFileSync(path.join(__dirname,'../luci-app-tungbox/htdocs/luci-static/resources/view/tungbox/api.js'),'utf8');
test('node probing starts a short job request and polls instead of waiting in RPC',async()=>{
 const calls=[];
 const rpc={declare:({method})=>async(...args)=>{
  calls.push({method,args});
  return {ok:true,data:method==='start_read_operation'?{job_id:1,pending:true}:{job_id:1,pending:false,result:{mode:'clash_api',delays:{node:12}}}};
 }};
 const api=new Function('baseclass','rpc','ui','window',source)({extend:o=>o},rpc,{}, {setTimeout:fn=>fn()});
 assert.deepEqual(await api.testNodes('node'),{mode:'clash_api',delays:{node:12}});
 assert.deepEqual(calls[0].args,['test_nodes',{node:'node'}]);
 assert.deepEqual(calls.map(c=>c.method),['start_read_operation','get_operation']);
});
