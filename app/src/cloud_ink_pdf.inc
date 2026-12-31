// Produce only the selected annotation plane. Never access the book bytes.
static int ink_pdf(void)
{
 unsigned off[7], pos=0;
#define EMIT(...) do{int z=snprintf((char*)buf+pos,MAX_INDEX-pos,__VA_ARGS__); \
 if(z<0||(unsigned)z>=MAX_INDEX-pos){return -EFBIG;}pos+=z;}while(0)
 EMIT("%%PDF-1.4\n");
 off[1]=pos;EMIT("1 0 obj\n<< /Type /Catalog /Pages 2 0 R >>\nendobj\n");
 off[2]=pos;EMIT("2 0 obj\n<< /Type /Pages /Count 1 /Kids [3 0 R] >>\nendobj\n");
 off[3]=pos;EMIT("3 0 obj\n<< /Type /Page /Parent 2 0 R /MediaBox [0 0 576 720] /Resources << /XObject << /I 5 0 R >> >> /Contents 4 0 R >>\nendobj\n");
 const char commands[]="q 576 0 0 720 0 0 cm /I Do Q\n";
 off[4]=pos;EMIT("4 0 obj\n<< /Length %u >>\nstream\n%sendstream\nendobj\n",(unsigned)strlen(commands),commands);
 off[5]=pos;EMIT("5 0 obj\n<< /Type /XObject /Subtype /Image /Width 1440 /Height 1800 /ColorSpace [/Indexed /DeviceRGB 7 <FFFFFF000000FF00FF00FF000000FF00FFFFFF0000FFFF00>] /BitsPerComponent 8 /Filter /RunLengthDecode /Length 6 0 R >>\nstream\n");
 unsigned start=pos;
 for(unsigned i=0;i<1440u*1800;){
  unsigned v=pigment_at(layer_bits,i,LAYER_PLANE),run=1;
  while(run<128&&i+run<1440u*1800&&pigment_at(layer_bits,i+run,LAYER_PLANE)==v)run++;
  if(pos+3>=MAX_INDEX)return -EFBIG;
  buf[pos++]=run==1?0:257-run;buf[pos++]=v;i+=run;
 }
 buf[pos++]=128;
 unsigned len=pos-start;
 EMIT("\nendstream\nendobj\n");
 off[6]=pos;EMIT("6 0 obj\n%u\nendobj\n",len);
 unsigned xref=pos;
 EMIT("xref\n0 7\n0000000000 65535 f \n");
 for(int i=1;i<=6;i++)EMIT("%010u 00000 n \n",off[i]);
 EMIT("trailer\n<< /Size 7 /Root 1 0 R >>\nstartxref\n%u\n%%%%EOF\n",xref);
#undef EMIT
 return pos;
}
