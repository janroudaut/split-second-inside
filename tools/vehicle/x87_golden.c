#include <stdio.h>
#include <math.h>
#include <stdlib.h>
#include <stdint.h>
#include <string.h>
static unsigned short CW24=0x007f;
static void setcw(unsigned short cw){__asm__ volatile("fldcw %0"::"m"(cw));}
static uint32_t fb(float f){uint32_t u;memcpy(&u,&f,4);return u;}
static float bf(uint32_t u){float f;memcpy(&f,&u,4);return f;}
static void pr(const char*op,float a,int hasb,float b,long double r){
  unsigned char m[16]={0};memcpy(m,&r,10);
  uint64_t mant;memcpy(&mant,m,8);unsigned ex=m[8]|(m[9]<<8);
  if(hasb)printf("%s %08x %08x => %016llx %04x\n",op,fb(a),fb(b),(unsigned long long)mant,ex);
  else printf("%s %08x => %016llx %04x\n",op,fb(a),(unsigned long long)mant,ex);
}
static float rnd(){return (float)rand()/RAND_MAX;}
static long double hsin(long double x){long double r;__asm__ volatile("fsin":"=t"(r):"0"(x));return r;}
static long double hcos(long double x){long double r;__asm__ volatile("fcos":"=t"(r):"0"(x));return r;}
static long double hpatan(long double y,long double x){long double r;__asm__ volatile("fpatan":"=t"(r):"0"(x),"u"(y):"st(1)");return r;}
static long double hf2(long double x){long double r;__asm__ volatile("f2xm1":"=t"(r):"0"(x));return r;}
static long double htan(long double x){long double r,one;__asm__ volatile("fptan":"=t"(one),"=u"(r):"0"(x));return r;}
int main(){
  srand(7);setcw(CW24);
  float vals[64];int nv=0;
  for(int k=-8;k<=8;k++){float b=(float)(k*1.57079632679489661923L);for(int d=-2;d<=2;d++){float v=b;uint32_t u=fb(b);if(b==0)continue;u+=d;v=bf(u);if(nv<64)vals[nv++]=v;}}
  for(int i=0;i<nv;i++){pr("sin",vals[i],0,0,hsin(vals[i]));pr("cos",vals[i],0,0,hcos(vals[i]));}
  pr("sin",0,0,0,hsin(0));pr("cos",0,0,0,hcos(0));
  for(int i=0;i<3000;i++){float a=(rnd()*2-1)*7;pr("sin",a,0,0,hsin(a));pr("cos",a,0,0,hcos(a));}
  for(int i=0;i<1000;i++){float a=(rnd()*2-1)*1;pr("sin",a,0,0,hsin(a));pr("cos",a,0,0,hcos(a));}
  for(int i=0;i<500;i++){float a=(rnd()*2-1)*100;pr("sin",a,0,0,hsin(a));pr("cos",a,0,0,hcos(a));}
  for(int i=0;i<500;i++){float a=(rnd()*2-1)*1e-3f;pr("sin",a,0,0,hsin(a));pr("tan",a,0,0,htan(a));}
  for(int i=0;i<1000;i++){float a=(rnd()*2-1)*1.5f;pr("tan",a,0,0,htan(a));}
  for(int i=0;i<3000;i++){float y=(rnd()*2-1)*3,x=(rnd()*2-1)*3;pr("atan2",y,1,x,hpatan(y,x));}
  for(int i=0;i<1000;i++){float y=rnd()*1,x=(rnd()*2-1);pr("atan2",y,1,x,hpatan(y,x));}
  float sp[]={0,-0.0f,1,-1,0.5f};for(int i=0;i<5;i++)for(int j=0;j<5;j++)pr("atan2",sp[i],1,sp[j],hpatan(sp[i],sp[j]));
  for(int i=0;i<3000;i++){float a=(rnd()*2-1);pr("f2xm1",a,0,0,hf2(a));}
  /* chained sequences under PC=24 */
  for(int i=0;i<3000;i++){ float x=rnd()*2-1; if(i<10)x=i/10.0f*0.99f; float a=1.0f+x,b=1.0f-x; float s=sqrtf(a*b);
    float r; float K=57.295776f;
    __asm__ volatile("flds %2; flds %1; fpatan; fmuls %3; fstps %0":"=m"(r):"m"(x),"m"(s),"m"(K):"st","st(1)");
    printf("acosdeg %08x => %08x\n",fb(x),fb(r));}
  for(int i=0;i<3000;i++){ float x=-rnd()*10; float r; long double l2e; 
    __asm__ volatile("flds %1; fldl2e; fmulp; fld %%st(0); frndint; fxch %%st(1); fsub %%st(1),%%st; f2xm1; fld1; faddp; fscale; fstps %0; fstp %%st(0)":"=m"(r):"m"(x):"st","st(1)");
    printf("exp %08x => %08x\n",fb(x),fb(r));}
  return 0;
}
