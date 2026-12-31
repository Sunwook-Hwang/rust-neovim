int main(void) {
 size_t checks=0;
 uint32_t rng=17;
 for (int n=0;n<200000;n++) {
  uint32_t a=rng, b=rng ^ 0xa55aa55a;
  assert(splitmix32(&a)==reovim_splitmix32(&host,&rng)); assert(a==rng); checks+=2;
  uint32_t state[4]={a,b,rng,(uint32_t)n}, copy[4]={a,b,rng,(uint32_t)n};
  assert(shuffle_xoshiro128starstar(&state[0],&state[1],&state[2],&state[3])==reovim_shuffle_xoshiro128starstar(&host,&copy[0],&copy[1],&copy[2],&copy[3]));
  for(int j=0;j<4;j++) assert(state[j]==copy[j]); checks+=5;
  int64_t x=(int64_t)(((uint64_t)a<<32)|b), y=(int32_t)rng;
  assert(num_divide(x,y)==reovim_num_divide(&host,x,y));
  assert(num_modulus(x,y)==reovim_num_modulus(&host,x,y)); checks+=2;
 }
 const int64_t edge[]={INT64_MIN,INT64_MIN+1,-9223372036854775807LL,-1,0,1,INT64_MAX};
 for(size_t i=0;i<sizeof(edge)/sizeof(*edge);i++) for(size_t j=0;j<sizeof(edge)/sizeof(*edge);j++) {
  assert(num_divide(edge[i],edge[j])==reovim_num_divide(&host,edge[i],edge[j]));checks++;
  // Original signed MIN % -1 is undefined; do not use it as a C oracle.
  if(edge[i]!=INT64_MIN || edge[j]!=-1) {assert(num_modulus(edge[i],edge[j])==reovim_num_modulus(&host,edge[i],edge[j]));checks++;}
 }
 printf("%zu original C arithmetic and PRNG state checks passed\n",checks);
}
