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

import com.caoccao.swc4j.ast.stmt.Swc4jAstTsInterfaceDecl;
import com.caoccao.swc4j.compiler.ByteCodeCompiler;
import com.caoccao.swc4j.compiler.asm.ClassWriter;
import com.caoccao.swc4j.compiler.asm.CodeBuilder;
import com.caoccao.swc4j.compiler.constants.ConstantJavaType;
import com.caoccao.swc4j.compiler.jdk17.ReturnTypeInfo;
import com.caoccao.swc4j.compiler.jdk17.TypeParameterScope;
import com.caoccao.swc4j.compiler.jdk17.ast.BaseAstProcessor;
import com.caoccao.swc4j.compiler.jdk17.ast.clazz.BridgeMethodProcessor;
import com.caoccao.swc4j.compiler.jdk17.ast.utils.GenericSignatureUtils;
import com.caoccao.swc4j.compiler.jdk17.ast.utils.MethodGenerationUtils;
import com.caoccao.swc4j.compiler.memory.CompilationContext;
import com.caoccao.swc4j.compiler.memory.JavaTypeInfo;
import com.caoccao.swc4j.compiler.memory.MethodInfo;
import com.caoccao.swc4j.exceptions.Swc4jByteCodeCompilerException;

import java.io.IOException;
import java.util.List;
import java.util.Map;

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
            interfaceWriter.setClassSignature(
                    GenericSignatureUtils.getInterfaceSignature(compiler, tsInterfaceDecl, typeInfo));
            for (Map.Entry<String, List<MethodInfo>> entry : typeInfo.getMethods().entrySet()) {
                for (MethodInfo methodInfo : entry.getValue()) {
                    if (methodInfo.isAbstract()) {
                        interfaceWriter.addAbstractMethod(MethodGenerationUtils.ACC_PUBLIC
                                        | MethodGenerationUtils.ACC_ABSTRACT
                                        | (methodInfo.isVarArgs() ? MethodGenerationUtils.ACC_VARARGS : 0),
                                methodInfo.methodName(), methodInfo.descriptor());
                    } else {
                        BridgeMethodProcessor.generateDefaultOverload(compiler, interfaceWriter, tsInterfaceDecl,
                                methodInfo, BridgeMethodProcessor.hasRestParameter(typeInfo, entry.getKey(), methodInfo));
                    }
                }
            }
            new BridgeMethodProcessor(compiler).generateDefaultOverloads(interfaceWriter, tsInterfaceDecl, internalName);
            BridgeMethodProcessor.addSourceNames(interfaceWriter, typeInfo);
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

}
