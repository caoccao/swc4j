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

import com.caoccao.swc4j.ast.expr.Swc4jAstIdent;
import com.caoccao.swc4j.ast.interfaces.ISwc4jAstTsType;
import com.caoccao.swc4j.ast.stmt.Swc4jAstTsInterfaceDecl;
import com.caoccao.swc4j.ast.ts.Swc4jAstTsExprWithTypeArgs;
import com.caoccao.swc4j.ast.ts.Swc4jAstTsTypeParam;
import com.caoccao.swc4j.ast.ts.Swc4jAstTsTypeRef;
import com.caoccao.swc4j.compiler.ByteCodeCompiler;
import com.caoccao.swc4j.compiler.asm.ClassWriter;
import com.caoccao.swc4j.compiler.asm.CodeBuilder;
import com.caoccao.swc4j.compiler.constants.ConstantJavaType;
import com.caoccao.swc4j.compiler.jdk17.ReturnTypeInfo;
import com.caoccao.swc4j.compiler.jdk17.TypeParameterScope;
import com.caoccao.swc4j.compiler.jdk17.ast.BaseAstProcessor;
import com.caoccao.swc4j.compiler.jdk17.ast.utils.AstUtils;
import com.caoccao.swc4j.compiler.jdk17.ast.utils.CallUtils;
import com.caoccao.swc4j.compiler.jdk17.ast.utils.ClassHierarchyUtils;
import com.caoccao.swc4j.compiler.jdk17.ast.utils.CodeGeneratorUtils;
import com.caoccao.swc4j.compiler.jdk17.ast.utils.MethodGenerationUtils;
import com.caoccao.swc4j.compiler.memory.CompilationContext;
import com.caoccao.swc4j.compiler.memory.JavaTypeInfo;
import com.caoccao.swc4j.compiler.memory.MethodInfo;
import com.caoccao.swc4j.compiler.utils.ScoreUtils;
import com.caoccao.swc4j.compiler.utils.TypeConversionUtils;
import com.caoccao.swc4j.exceptions.Swc4jByteCodeCompilerException;

import java.io.IOException;
import java.util.List;

/**
 * Processes TypeScript interface declarations and generates Java interface bytecode.
 */
public final class TsInterfaceDeclProcessor extends BaseAstProcessor<Swc4jAstTsInterfaceDecl> {
    // ACC_PUBLIC | ACC_INTERFACE | ACC_ABSTRACT
    private static final int INTERFACE_ACCESS_FLAGS = 0x0001 | 0x0200 | 0x0400;

    /**
     * Constructs a processor with the specified compiler.
     *
     * @param compiler the bytecode compiler
     */
    public TsInterfaceDeclProcessor(ByteCodeCompiler compiler) {
        super(compiler);
    }

    /**
     * Get the generic signature of an interface. The bounds and the type arguments are the types that the compiler
     * uses, so reflection finds a class for each of them.
     */
    private String buildClassSignature(Swc4jAstTsInterfaceDecl tsInterfaceDecl, JavaTypeInfo typeInfo)
            throws Swc4jByteCodeCompilerException {
        List<Swc4jAstTsTypeParam> typeParams = tsInterfaceDecl.getTypeParams().get().getParams();
        StringBuilder signature = new StringBuilder("<");
        for (Swc4jAstTsTypeParam typeParam : typeParams) {
            signature.append(typeParam.getName().getSym()).append(':');
            if (typeParam.getConstraint().isEmpty()) {
                signature.append(ConstantJavaType.LJAVA_LANG_OBJECT);
                continue;
            }
            String bound = getTypeSignature(typeParam.getConstraint().get(), typeParams);
            boolean isInterface = TypeConversionUtils.isObjectDescriptor(bound) && ClassHierarchyUtils.isInterface(
                    compiler, TypeConversionUtils.descriptorToInternalName(bound));
            // The first bound is a class, which is empty if there is only an interface
            signature.append(isInterface ? ":" : "").append(
                    TypeConversionUtils.isArrayDescriptor(bound) ? ConstantJavaType.LJAVA_LANG_OBJECT : bound);
        }
        signature.append('>').append(ConstantJavaType.LJAVA_LANG_OBJECT);
        for (int i = 0; i < tsInterfaceDecl.getExtends().size(); i++) {
            Swc4jAstTsExprWithTypeArgs extendsExpr = tsInterfaceDecl.getExtends().get(i);
            signature.append('L').append(typeInfo.getParentTypeInfos().get(i).getInternalName());
            if (extendsExpr.getTypeArgs().isPresent()) {
                signature.append('<');
                for (ISwc4jAstTsType typeArg : extendsExpr.getTypeArgs().get().getParams()) {
                    signature.append(getTypeSignature(typeArg, typeParams));
                }
                signature.append('>');
            }
            signature.append(';');
        }
        return signature.toString();
    }

    @Override
    public void generate(CodeBuilder code, ClassWriter classWriter, Swc4jAstTsInterfaceDecl tsInterfaceDecl, ReturnTypeInfo returnTypeInfo) throws Swc4jByteCodeCompilerException {
        // An ambient interface has no class
        if (tsInterfaceDecl.isDeclare()) {
            return;
        }
        String currentPackage = compiler.getMemory().getScopedPackage().getCurrentPackage();
        String interfaceName = tsInterfaceDecl.getId().getSym();
        String internalName = (currentPackage.isEmpty() ? interfaceName : currentPackage + "." + interfaceName)
                .replace('.', '/');
        JavaTypeInfo typeInfo =
                compiler.getMemory().getScopedJavaTypeRegistry().resolveByInternalName(internalName);
        ClassWriter interfaceWriter = new ClassWriter(internalName, ConstantJavaType.JAVA_LANG_OBJECT,
                typeInfo.getParentTypeInfos().stream().map(JavaTypeInfo::getInternalName).toArray(String[]::new));
        interfaceWriter.setAccessFlags(INTERFACE_ACCESS_FLAGS);
        CompilationContext context = compiler.getMemory().getCompilationContext();
        TypeParameterScope typeParameterScope =
                tsInterfaceDecl.getTypeParams().map(TypeParameterScope::fromDecl).orElse(null);
        context.pushTypeParameterScope(typeParameterScope);
        try {
            if (typeParameterScope != null && !typeParameterScope.isEmpty()) {
                interfaceWriter.setClassSignature(buildClassSignature(tsInterfaceDecl, typeInfo));
            }
            for (List<MethodInfo> methodInfos : typeInfo.getMethods().values()) {
                for (MethodInfo methodInfo : methodInfos) {
                    if (methodInfo.isAbstract()) {
                        interfaceWriter.addAbstractMethod(MethodGenerationUtils.ACC_PUBLIC
                                        | MethodGenerationUtils.ACC_ABSTRACT
                                        | (methodInfo.isVarArgs() ? MethodGenerationUtils.ACC_VARARGS : 0),
                                methodInfo.methodName(), methodInfo.descriptor());
                    } else {
                        generateDefaultMethod(interfaceWriter, tsInterfaceDecl, methodInfo);
                    }
                }
            }
            compiler.getMemory().addByteCode(internalName, interfaceWriter.toByteArray(), tsInterfaceDecl);
        } catch (IOException | IllegalStateException e) {
            throw new Swc4jByteCodeCompilerException(getSourceCode(), tsInterfaceDecl,
                    "Failed to generate bytecode for interface: " + e.getMessage(), e);
        } finally {
            if (typeParameterScope != null && !typeParameterScope.isEmpty()) {
                context.popTypeParameterScope();
            }
        }
    }

    /**
     * Generate the overload of a method for its optional parameters, which are null.
     */
    private void generateDefaultMethod(
            ClassWriter classWriter, Swc4jAstTsInterfaceDecl tsInterfaceDecl, MethodInfo methodInfo)
            throws Swc4jByteCodeCompilerException {
        String fullDescriptor = methodInfo.signature().fullDescriptor();
        List<String> paramTypes = ScoreUtils.parseParameterDescriptors(methodInfo.descriptor());
        List<String> fullParamTypes = ScoreUtils.parseParameterDescriptors(fullDescriptor);
        CodeBuilder code = new CodeBuilder();
        code.aload(0);
        int slot = 1;
        for (int i = 0; i < fullParamTypes.size(); i++) {
            String type = fullParamTypes.get(i);
            if (i < paramTypes.size()) {
                CodeGeneratorUtils.loadParameter(code, slot, type);
                slot += CodeGeneratorUtils.getSlotSize(type);
            } else if (TypeConversionUtils.isArrayDescriptor(type)) {
                // A rest parameter after an optional one
                code.iconst(0);
                CodeGeneratorUtils.newArray(code, classWriter, TypeConversionUtils.getArrayElementType(type));
            } else {
                code.aconst_null();
            }
        }
        CallUtils.generateInterfaceCall(
                code, classWriter, classWriter.getClassName(), methodInfo.methodName(), fullDescriptor);
        CodeGeneratorUtils.generateReturn(
                code, compiler.getTypeResolver().createReturnTypeInfoFromDescriptor(methodInfo.returnType()));
        MethodGenerationUtils.addMethod(compiler, classWriter, code, MethodGenerationUtils.ACC_PUBLIC,
                methodInfo.methodName(), methodInfo.descriptor(), tsInterfaceDecl, null);
    }

    private String getTypeSignature(ISwc4jAstTsType type, List<Swc4jAstTsTypeParam> typeParams)
            throws Swc4jByteCodeCompilerException {
        if (type instanceof Swc4jAstTsTypeRef typeRef && typeRef.getTypeName() instanceof Swc4jAstIdent ident
                && typeParams.stream().anyMatch(typeParam -> typeParam.getName().getSym().equals(ident.getSym()))) {
            return "T" + AstUtils.extractQualifiedName(typeRef.getTypeName()) + ";";
        }
        return TypeConversionUtils.getWrapperType(compiler.getTypeResolver().mapTsTypeToDescriptor(type));
    }
}
