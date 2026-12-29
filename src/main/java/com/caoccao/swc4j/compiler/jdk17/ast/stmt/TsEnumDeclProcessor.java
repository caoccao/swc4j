/*
 * Copyright (c) 2026-2027. caoccao.com Sam Cao
 *
 * Licensed under the Apache License, Version 2.0 (the "License");
 * you may not use this file except in compliance with the License.
 * You may obtain a copy of the License at
 *
 *     http://www.apache.org/licenses/LICENSE-2.0
 *
 * Unless required by applicable law or agreed to in writing, software
 * distributed under the License is distributed on an "AS IS" BASIS,
 * WITHOUT WARRANTIES OR CONDITIONS OF ANY KIND, either express or implied.
 * See the License for the specific language governing permissions and
 * limitations under the License.
 */

package com.caoccao.swc4j.compiler.jdk17.ast.stmt;

import com.caoccao.swc4j.ast.stmt.Swc4jAstTsEnumDecl;
import com.caoccao.swc4j.compiler.ByteCodeCompiler;
import com.caoccao.swc4j.compiler.asm.ClassWriter;
import com.caoccao.swc4j.compiler.asm.CodeBuilder;
import com.caoccao.swc4j.compiler.constants.ConstantJavaDescriptor;
import com.caoccao.swc4j.compiler.constants.ConstantJavaMethod;
import com.caoccao.swc4j.compiler.constants.ConstantJavaType;
import com.caoccao.swc4j.compiler.jdk17.ReturnTypeInfo;
import com.caoccao.swc4j.compiler.jdk17.ast.BaseAstProcessor;
import com.caoccao.swc4j.compiler.jdk17.ast.utils.CodeGeneratorUtils;
import com.caoccao.swc4j.compiler.jdk17.ast.utils.MethodGenerationUtils;
import com.caoccao.swc4j.compiler.memory.JavaTypeInfo;
import com.caoccao.swc4j.compiler.utils.TypeConversionUtils;
import com.caoccao.swc4j.exceptions.Swc4jByteCodeCompilerException;

import java.io.IOException;
import java.util.ArrayList;
import java.util.List;
import java.util.Map;

/**
 * Generates a Java enum for each TypeScript enum. The members and their values are known from
 * {@link com.caoccao.swc4j.compiler.jdk17.EnumCollector}.
 */
public final class TsEnumDeclProcessor extends BaseAstProcessor<Swc4jAstTsEnumDecl> {
    // ACC_PRIVATE
    private static final int ACC_PRIVATE = 0x0002;
    // ACC_PUBLIC | ACC_FINAL | ACC_SUPER | ACC_ENUM
    private static final int ENUM_ACCESS_FLAGS = 0x0001 | 0x0010 | 0x0020 | 0x4000;
    private static final String FIELD_VALUE = "value";
    private static final String FIELD_VALUES = "$VALUES";
    // ACC_PUBLIC | ACC_STATIC | ACC_FINAL | ACC_ENUM
    private static final int MEMBER_ACCESS_FLAGS = 0x0001 | 0x0008 | 0x0010 | 0x4000;

    /**
     * Constructs a processor with the specified compiler.
     *
     * @param compiler the bytecode compiler
     */
    public TsEnumDeclProcessor(ByteCodeCompiler compiler) {
        super(compiler);
    }

    private static String getConstructorDescriptor(String valueType) {
        return "(Ljava/lang/String;I" + valueType + ")V";
    }

    @Override
    public void generate(CodeBuilder code, ClassWriter classWriter, Swc4jAstTsEnumDecl tsEnumDecl, ReturnTypeInfo returnTypeInfo) throws Swc4jByteCodeCompilerException {
        // An ambient enum has no class
        if (tsEnumDecl.isDeclare()) {
            return;
        }
        String currentPackage = compiler.getMemory().getScopedPackage().getCurrentPackage();
        String enumName = tsEnumDecl.getId().getSym();
        String internalName = (currentPackage.isEmpty() ? enumName : currentPackage + "." + enumName).replace('.', '/');
        JavaTypeInfo typeInfo = compiler.getMemory().getScopedJavaTypeRegistry().resolveByInternalName(internalName);
        String valueType = typeInfo.getEnumValues().values().iterator().next() instanceof String
                ? ConstantJavaType.LJAVA_LANG_STRING : ConstantJavaType.ABBR_INTEGER;
        String enumDescriptor = "L" + internalName + ";";
        ClassWriter enumWriter = new ClassWriter(internalName, ConstantJavaType.JAVA_LANG_ENUM);
        enumWriter.setAccessFlags(ENUM_ACCESS_FLAGS);
        enumWriter.addInterface("com/caoccao/swc4j/compiler/jdk17/ast/utils/EnumValue");
        typeInfo.getFields().values().forEach(fieldInfo ->
                enumWriter.addField(MEMBER_ACCESS_FLAGS, fieldInfo.name(), enumDescriptor));
        enumWriter.addField(ACC_PRIVATE | MethodGenerationUtils.ACC_FINAL, FIELD_VALUE, valueType);
        enumWriter.addField(ACC_PRIVATE | MethodGenerationUtils.ACC_STATIC | MethodGenerationUtils.ACC_FINAL,
                FIELD_VALUES, ConstantJavaType.ARRAY_PREFIX + enumDescriptor);
        try {
            generateConstructor(enumWriter, tsEnumDecl, valueType);
            generateStaticInitializer(enumWriter, tsEnumDecl, typeInfo, valueType);
            generateValuesMethod(enumWriter, tsEnumDecl);
            generateValueOfMethod(enumWriter, tsEnumDecl);
            generateGetValueMethod(enumWriter, tsEnumDecl, valueType);
            generateGetEnumValueMethod(enumWriter, tsEnumDecl, valueType);
            generateFromValueMethod(enumWriter, tsEnumDecl, valueType);
            compiler.getMemory().addByteCode(internalName, enumWriter.toByteArray(), tsEnumDecl);
        } catch (IOException | IllegalStateException e) {
            throw new Swc4jByteCodeCompilerException(getSourceCode(), tsEnumDecl,
                    "Failed to generate bytecode for enum " + enumName + ": " + e.getMessage(), e);
        }
    }

    private void generateConstructor(ClassWriter classWriter, Swc4jAstTsEnumDecl enumDecl, String valueType)
            throws Swc4jByteCodeCompilerException {
        var cp = classWriter.getConstantPool();
        CodeBuilder code = new CodeBuilder();
        code.aload(0);
        code.aload(1);
        code.iload(2);
        code.invokespecial(cp.addMethodRef(
                ConstantJavaType.JAVA_LANG_ENUM, ConstantJavaMethod.METHOD_INIT, "(Ljava/lang/String;I)V"));
        code.aload(0);
        CodeGeneratorUtils.loadParameter(code, 3, valueType);
        code.putfield(cp.addFieldRef(classWriter.getClassName(), FIELD_VALUE, valueType));
        code.returnVoid();
        MethodGenerationUtils.addMethod(compiler, classWriter, code, ACC_PRIVATE,
                ConstantJavaMethod.METHOD_INIT, getConstructorDescriptor(valueType), enumDecl, null);
    }

    /**
     * Generate fromValue(), which returns the first member with a value.
     */
    private void generateFromValueMethod(ClassWriter classWriter, Swc4jAstTsEnumDecl enumDecl, String valueType)
            throws Swc4jByteCodeCompilerException {
        var cp = classWriter.getConstantPool();
        boolean isString = ConstantJavaType.LJAVA_LANG_STRING.equals(valueType);
        String enumDescriptor = "L" + classWriter.getClassName() + ";";
        CodeBuilder code = new CodeBuilder();
        // Slot 0 is the value, slot 1 is the array, slot 2 is the index
        code.getstatic(cp.addFieldRef(
                classWriter.getClassName(), FIELD_VALUES, ConstantJavaType.ARRAY_PREFIX + enumDescriptor));
        code.astore(1);
        code.iconst(0);
        code.istore(2);
        int loopLabel = code.getCurrentOffset();
        code.iload(2);
        code.aload(1);
        code.arraylength();
        int endBranch = code.getCurrentOffset();
        code.if_icmpge(0);
        code.aload(1);
        code.iload(2);
        code.aaload();
        code.getfield(cp.addFieldRef(classWriter.getClassName(), FIELD_VALUE, valueType));
        CodeGeneratorUtils.loadParameter(code, 0, valueType);
        int nextBranch;
        if (isString) {
            code.invokevirtual(cp.addMethodRef(ConstantJavaType.JAVA_LANG_STRING,
                    ConstantJavaMethod.METHOD_EQUALS, ConstantJavaDescriptor.LJAVA_LANG_OBJECT__Z));
            nextBranch = code.getCurrentOffset();
            code.ifeq(0);
        } else {
            nextBranch = code.getCurrentOffset();
            code.if_icmpne(0);
        }
        code.aload(1);
        code.iload(2);
        code.aaload();
        code.areturn();
        CodeGeneratorUtils.patchBranches(code, List.of(nextBranch));
        code.iinc(2, 1);
        CodeGeneratorUtils.emitBackwardGoto(code, loopLabel);
        CodeGeneratorUtils.patchBranches(code, List.of(endBranch));
        // throw new IllegalArgumentException("Invalid value: " + value)
        code.newInstance(cp.addClass(ConstantJavaType.JAVA_LANG_ILLEGALARGUMENTEXCEPTION));
        code.dup();
        code.ldc(cp.addString("Invalid value: "));
        CodeGeneratorUtils.loadParameter(code, 0, valueType);
        code.invokestatic(cp.addMethodRef(ConstantJavaType.JAVA_LANG_STRING, ConstantJavaMethod.METHOD_VALUE_OF,
                isString ? ConstantJavaDescriptor.LJAVA_LANG_OBJECT__LJAVA_LANG_STRING : "(I)Ljava/lang/String;"));
        code.invokevirtual(cp.addMethodRef(ConstantJavaType.JAVA_LANG_STRING,
                "concat", "(Ljava/lang/String;)Ljava/lang/String;"));
        code.invokespecial(cp.addMethodRef(ConstantJavaType.JAVA_LANG_ILLEGALARGUMENTEXCEPTION,
                ConstantJavaMethod.METHOD_INIT, "(Ljava/lang/String;)V"));
        code.athrow();
        MethodGenerationUtils.addMethod(compiler, classWriter, code,
                MethodGenerationUtils.ACC_PUBLIC | MethodGenerationUtils.ACC_STATIC,
                "fromValue", "(" + valueType + ")" + enumDescriptor, enumDecl, null);
    }

    private void generateGetEnumValueMethod(ClassWriter classWriter, Swc4jAstTsEnumDecl enumDecl, String valueType)
            throws Swc4jByteCodeCompilerException {
        CodeBuilder code = new CodeBuilder();
        code.aload(0);
        code.getfield(classWriter.getConstantPool().addFieldRef(classWriter.getClassName(), FIELD_VALUE, valueType));
        if (TypeConversionUtils.isPrimitiveType(valueType)) {
            TypeConversionUtils.boxPrimitiveType(
                    code, classWriter, valueType, TypeConversionUtils.getWrapperType(valueType));
        }
        code.areturn();
        MethodGenerationUtils.addMethod(compiler, classWriter, code,
                MethodGenerationUtils.ACC_PUBLIC | MethodGenerationUtils.ACC_SYNTHETIC,
                "getEnumValue", ConstantJavaDescriptor.__LJAVA_LANG_OBJECT, enumDecl, null);
    }

    private void generateGetValueMethod(ClassWriter classWriter, Swc4jAstTsEnumDecl enumDecl, String valueType)
            throws Swc4jByteCodeCompilerException {
        CodeBuilder code = new CodeBuilder();
        code.aload(0);
        code.getfield(classWriter.getConstantPool().addFieldRef(classWriter.getClassName(), FIELD_VALUE, valueType));
        CodeGeneratorUtils.generateReturn(
                code, compiler.getTypeResolver().createReturnTypeInfoFromDescriptor(valueType));
        MethodGenerationUtils.addMethod(compiler, classWriter, code, MethodGenerationUtils.ACC_PUBLIC,
                ConstantJavaMethod.METHOD_GET_VALUE, "()" + valueType, enumDecl, null);
    }

    private void generateStaticInitializer(
            ClassWriter classWriter, Swc4jAstTsEnumDecl enumDecl, JavaTypeInfo typeInfo, String valueType)
            throws Swc4jByteCodeCompilerException {
        var cp = classWriter.getConstantPool();
        String enumDescriptor = "L" + classWriter.getClassName() + ";";
        int enumClass = cp.addClass(classWriter.getClassName());
        List<Integer> fieldRefs = new ArrayList<>();
        CodeBuilder code = new CodeBuilder();
        for (Map.Entry<String, Object> entry : typeInfo.getEnumValues().entrySet()) {
            String constantName = typeInfo.getField(entry.getKey()).name();
            code.newInstance(enumClass);
            code.dup();
            code.ldc(cp.addString(constantName));
            CodeGeneratorUtils.loadInt(code, classWriter, fieldRefs.size());
            if (entry.getValue() instanceof Integer number) {
                CodeGeneratorUtils.loadInt(code, classWriter, number);
            } else {
                code.ldc(cp.addString((String) entry.getValue()));
            }
            code.invokespecial(cp.addMethodRef(classWriter.getClassName(),
                    ConstantJavaMethod.METHOD_INIT, getConstructorDescriptor(valueType)));
            fieldRefs.add(cp.addFieldRef(classWriter.getClassName(), constantName, enumDescriptor));
            code.putstatic(fieldRefs.get(fieldRefs.size() - 1));
        }
        CodeGeneratorUtils.loadInt(code, classWriter, fieldRefs.size());
        code.anewarray(enumClass);
        for (int i = 0; i < fieldRefs.size(); i++) {
            code.dup();
            CodeGeneratorUtils.loadInt(code, classWriter, i);
            code.getstatic(fieldRefs.get(i));
            code.aastore();
        }
        code.putstatic(cp.addFieldRef(
                classWriter.getClassName(), FIELD_VALUES, ConstantJavaType.ARRAY_PREFIX + enumDescriptor));
        code.returnVoid();
        MethodGenerationUtils.addMethod(compiler, classWriter, code, MethodGenerationUtils.ACC_STATIC,
                "<clinit>", ConstantJavaDescriptor.__V, enumDecl, null);
    }

    private void generateValueOfMethod(ClassWriter classWriter, Swc4jAstTsEnumDecl enumDecl)
            throws Swc4jByteCodeCompilerException {
        var cp = classWriter.getConstantPool();
        int enumClass = cp.addClass(classWriter.getClassName());
        CodeBuilder code = new CodeBuilder();
        code.ldc(enumClass);
        code.aload(0);
        code.invokestatic(cp.addMethodRef(ConstantJavaType.JAVA_LANG_ENUM, ConstantJavaMethod.METHOD_VALUE_OF,
                "(Ljava/lang/Class;Ljava/lang/String;)Ljava/lang/Enum;"));
        code.checkcast(enumClass);
        code.areturn();
        MethodGenerationUtils.addMethod(compiler, classWriter, code,
                MethodGenerationUtils.ACC_PUBLIC | MethodGenerationUtils.ACC_STATIC,
                ConstantJavaMethod.METHOD_VALUE_OF, "(Ljava/lang/String;)L" + classWriter.getClassName() + ";",
                enumDecl, null);
    }

    private void generateValuesMethod(ClassWriter classWriter, Swc4jAstTsEnumDecl enumDecl)
            throws Swc4jByteCodeCompilerException {
        var cp = classWriter.getConstantPool();
        String arrayDescriptor = "[L" + classWriter.getClassName() + ";";
        CodeBuilder code = new CodeBuilder();
        code.getstatic(cp.addFieldRef(classWriter.getClassName(), FIELD_VALUES, arrayDescriptor));
        code.invokevirtual(cp.addMethodRef(
                ConstantJavaType.JAVA_LANG_OBJECT, "clone", ConstantJavaDescriptor.__LJAVA_LANG_OBJECT));
        code.checkcast(cp.addClass(arrayDescriptor));
        code.areturn();
        MethodGenerationUtils.addMethod(compiler, classWriter, code,
                MethodGenerationUtils.ACC_PUBLIC | MethodGenerationUtils.ACC_STATIC,
                ConstantJavaMethod.METHOD_VALUES, "()" + arrayDescriptor, enumDecl, null);
    }
}
